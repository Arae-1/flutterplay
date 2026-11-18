// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/librarymodel.h"

#include <QAbstractItemModelTester>
#include <QElapsedTimer>
#include <QSignalSpy>
#include <QTest>

#include <optional>

using namespace Araeplay;

namespace
{
Song makeSong(int number, const QString &albumId = QStringLiteral("al"))
{
    Song song;
    song.id = QStringLiteral("s%1").arg(number, 4, 10, QLatin1Char('0'));
    song.title = QStringLiteral("Title %1").arg(number, 4, 10, QLatin1Char('0'));
    song.albumId = albumId;
    song.albumName = QStringLiteral("Album");
    song.artistName = QStringLiteral("Artist");
    song.trackNumber = number;
    song.durationMs = 1000 * number;
    return song;
}
} // namespace

class TestLibraryModel : public QObject
{
    Q_OBJECT

private:
    LibraryService m_service;

    template<typename R>
    R read(std::function<R(LibraryStore &)> job)
    {
        std::optional<R> result;
        m_service.run<R>(std::move(job), &m_service, [&result](R value) {
            result = std::move(value);
        });
        QElapsedTimer timer;
        timer.start();
        while (!result && timer.elapsed() < 10'000) {
            QTest::qWait(2);
        }
        return result.value_or(R());
    }

    void write(std::function<bool(LibraryStore &)> job)
    {
        QVERIFY(read<bool>(std::move(job)));
    }

    /// Load all pages of the model.
    static void loadAll(LibraryModel &model)
    {
        QElapsedTimer timer;
        timer.start();
        while (timer.elapsed() < 10'000) {
            if (model.canFetchMore({})) {
                model.fetchMore({});
            } else if (!model.isLoading()) {
                return;
            }
            QTest::qWait(2);
        }
    }

private Q_SLOTS:
    void theQueryOfAListTakesTheKeysOfThePage()
    {
        const QVariantMap list{{QStringLiteral("albumId"), QStringLiteral("a1")},
                               {QStringLiteral("artistId"), QStringLiteral("r1")},
                               {QStringLiteral("genre"), QStringLiteral("Rock")},
                               {QStringLiteral("playlistId"), QStringLiteral("p1")},
                               {QStringLiteral("starredOnly"), true},
                               {QStringLiteral("sort"), QStringLiteral("title")}};
        const LibraryQuery online = songQueryFromList(list, false);
        QCOMPARE(online.entity, LibraryEntity::Song);
        QCOMPARE(online.albumId, QStringLiteral("a1"));
        QCOMPARE(online.artistId, QStringLiteral("r1"));
        QCOMPARE(online.genre, QStringLiteral("Rock"));
        QCOMPARE(online.playlistId, QStringLiteral("p1"));
        QVERIFY(online.starredOnly);
        QCOMPARE(online.sort, (SortSpec{QStringLiteral("title"), false}));
        QVERIFY(!online.playableOnly);
        LibraryQuery offline = online;
        offline.playableOnly = true;
        QCOMPARE(songQueryFromList(list, true), offline);
        QCOMPARE(songQueryFromList({}, false), [] {
            LibraryQuery query;
            query.entity = LibraryEntity::Song;
            return query;
        }());
    }

    void init()
    {
        std::optional<QString> error;
        m_service.open(QStringLiteral(":memory:"), &m_service, [&error](QString e) {
            error = e;
        });
        QTRY_VERIFY(error.has_value());
        QVERIFY2(error->isEmpty(), qPrintable(*error));
    }

    void withoutALibraryNothingCanBeFetched()
    {
        LibraryModel model;
        QVERIFY(!model.canFetchMore({}));
        QCOMPARE(model.rowCount(), 0);
    }

    void emptyLibraryEndsAfterOnePage()
    {
        LibraryModel model;
                model.setLibrary(&m_service);
        QVERIFY(model.canFetchMore({}));
        QCOMPARE(model.totalCount(), -1);
        loadAll(model);
        QCOMPARE(model.totalCount(), 0);
        QVERIFY(!model.canFetchMore({}));
    }

    void rowsComeInPages()
    {
        write([](LibraryStore &store) {
            QList<Song> songs;
            for (int i = 0; i < 250; ++i) {
                songs.append(makeSong(i));
            }
            return store.upsertSongs(songs, 1);
        });
        LibraryModel model;
                model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);

        QVERIFY(model.canFetchMore({}));
        model.fetchMore({});
        QVERIFY(model.isLoading());
        QVERIFY(!model.canFetchMore({}));
        QTRY_COMPARE(model.rowCount(), 100);
        QCOMPARE(model.totalCount(), 250);
        QVERIFY(!model.isLoading());

        model.fetchMore({});
        QTRY_COMPARE(model.rowCount(), 200);
        model.fetchMore({});
        QTRY_COMPARE(model.rowCount(), 250);
        QVERIFY(!model.canFetchMore({}));
    }

    void dataComesFromTheRecordProperties()
    {
        write([](LibraryStore &store) {
            return store.upsertSongs({makeSong(7)}, 1);
        });
        LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);

        const QHash<int, QByteArray> roles = model.roleNames();
        const int titleRole = roles.key("title");
        const int durationRole = roles.key("durationMs");
        const int starredRole = roles.key("starred");
        QVERIFY(titleRole != 0);
        QCOMPARE(model.data(model.index(0), titleRole).toString(), QStringLiteral("Title 0007"));
        QCOMPARE(model.data(model.index(0), durationRole).toLongLong(), 7000);
        QCOMPARE(model.data(model.index(0), starredRole).toBool(), false);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0007"));
        QVERIFY(!model.item(5).isValid());
    }

    void changingTheEntityChangesTheRoles()
    {
        write([](LibraryStore &store) {
            Album album;
            album.id = QStringLiteral("a1");
            album.name = QStringLiteral("Blue");
            return store.upsertAlbums({album}, 1) && store.upsertSongs({makeSong(1)}, 1);
        });
        LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setLibrary(&m_service);
        QCOMPARE(model.entity(), QStringLiteral("album"));
        QVERIFY(model.roleNames().values().contains("coverArtId"));
        QVERIFY(!model.roleNames().values().contains("title"));
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);

        model.setEntity(QStringLiteral("song"));
        QCOMPARE(model.rowCount(), 0);
        QVERIFY(model.roleNames().values().contains("title"));
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0001"));
    }

    void unknownEntityNameSelectsAlbums()
    {
        LibraryModel model;
        model.setEntity(QStringLiteral("nonsense"));
        QCOMPARE(model.entity(), QStringLiteral("album"));
    }

    void filterChangeStartsAgain()
    {
        write([](LibraryStore &store) {
            return store.upsertSongs({makeSong(1, QStringLiteral("x")), makeSong(2, QStringLiteral("y")), makeSong(3, QStringLiteral("y"))}, 1);
        });
        LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.rowCount(), 3);

        model.setAlbumId(QStringLiteral("y"));
        QCOMPARE(model.rowCount(), 0);
        loadAll(model);
        QCOMPARE(model.rowCount(), 2);
        QCOMPARE(model.totalCount(), 2);
    }

    void answerForAnOldQueryIsDropped()
    {
        write([](LibraryStore &store) {
            return store.upsertSongs({makeSong(1, QStringLiteral("x")), makeSong(2, QStringLiteral("y"))}, 1);
        });
        LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);
        model.fetchMore({}); // The request is on its way ...
        model.setAlbumId(QStringLiteral("y")); // ... and the query changes before the answer arrives.
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);
        QCOMPARE(model.item(0).value<Song>().albumId, QStringLiteral("y"));
    }

    void starredOnlyFilter()
    {
        write([](LibraryStore &store) {
            Song starred = makeSong(1);
            starred.starredAt = QStringLiteral("T");
            return store.upsertSongs({starred, makeSong(2)}, 1);
        });
        LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setStarredOnly(true);
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s0001"));
    }

    void playlistOwnerAndSharedFilters()
    {
        write([](LibraryStore &store) {
            Playlist own;
            own.id = QStringLiteral("p1");
            own.name = QStringLiteral("Own");
            own.owner = QStringLiteral("ann");
            Playlist shared;
            shared.id = QStringLiteral("p2");
            shared.name = QStringLiteral("Shared");
            shared.owner = QStringLiteral("bob");
            return store.replacePlaylists({own, shared});
        });

        LibraryModel model;
        QSignalSpy filterSpy(&model, &LibraryModel::filterChanged);
        model.setEntity(QStringLiteral("playlist"));
        model.setPlaylistOwner(QStringLiteral("ann"));
        QCOMPARE(model.playlistOwner(), QStringLiteral("ann"));
        QVERIFY(!model.sharedPlaylistsOnly());
        QCOMPARE(filterSpy.size(), 1);
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);
        QCOMPARE(model.item(0).value<Playlist>().id, QStringLiteral("p1"));

        model.setSharedPlaylistsOnly(true);
        QVERIFY(model.sharedPlaylistsOnly());
        QCOMPARE(filterSpy.size(), 2);
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);
        QCOMPARE(model.item(0).value<Playlist>().id, QStringLiteral("p2"));
    }

    void newRowsAppearAfterTheLibraryChanges()
    {
        write([](LibraryStore &store) {
            return store.upsertSongs({makeSong(1)}, 1);
        });
        LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.rowCount(), 1);

        write([](LibraryStore &store) {
            return store.upsertSongs({makeSong(2)}, 2);
        });
        m_service.notifyChanged();
        QTRY_COMPARE(model.rowCount(), 2);
        QCOMPARE(model.totalCount(), 2);
    }

    void changedValuesKeepTheRowsInPlace()
    {
        write([](LibraryStore &store) {
            return store.upsertSongs({makeSong(1), makeSong(2)}, 1);
        });
        LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);
        loadAll(model);

        QSignalSpy reset(&model, &QAbstractItemModel::modelReset);
        QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
        write([](LibraryStore &store) {
            Song song = makeSong(1);
            song.rating = 5;
            return store.upsertSongs({song}, 2);
        });
        m_service.notifyChanged();
        QTRY_VERIFY(!changed.isEmpty());
        QCOMPARE(reset.size(), 0);
        QCOMPARE(model.item(0).value<Song>().rating, 5);
    }

    void libraryOfTenThousandSongsIsReadLazily()
    {
        write([](LibraryStore &store) {
            for (int start = 0; start < 10'000; start += 500) {
                QList<Song> songs;
                for (int i = start; i < start + 500; ++i) {
                    songs.append(makeSong(i));
                }
                if (!store.upsertSongs(songs, 1)) {
                    return false;
                }
            }
            return true;
        });
        LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);
        model.fetchMore({});
        QTRY_COMPARE(model.rowCount(), LibraryModel::kPageSize);
        QCOMPARE(model.totalCount(), 10'000);
        // Only the first page is in memory.
        QCOMPARE(model.rowCount(), 100);
    }
};

QTEST_MAIN(TestLibraryModel)
#include "tst_librarymodel.moc"
