// SPDX-License-Identifier: GPL-3.0-or-later
// The property "playableOnly" of the library model: the lists of the offline mode. The tests use a database in memory only.
#include "core/library/librarymodel.h"
#include "core/offline/offlinestore.h"

#include <QAbstractItemModelTester>
#include <QElapsedTimer>
#include <QSignalSpy>
#include <QTest>

#include <optional>

using namespace Araeplay;

namespace
{
Song makeSong(const QString &id)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Title ") + id;
    song.albumId = QStringLiteral("al");
    song.albumName = QStringLiteral("Album");
    song.artistId = QStringLiteral("ar");
    song.artistName = QStringLiteral("Artist");
    song.durationMs = 10'000;
    return song;
}

FinishedFile finished(const QString &songId)
{
    FinishedFile file;
    file.songId = songId;
    file.path = QStringLiteral("media/%1.flac").arg(songId);
    file.size = 1000;
    file.suffix = QStringLiteral("flac");
    return file;
}
} // namespace

class TestPlayableModel : public QObject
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
    /// The album "al" has the songs s1 to s5 in the library cache. A pin needs all five. The files of s1 and s2 are on the disk.
    void init()
    {
        std::optional<QString> error;
        m_service.open(QStringLiteral(":memory:"), &m_service, [&error](QString e) {
            error = e;
        });
        QTRY_VERIFY(error.has_value());
        QVERIFY2(error->isEmpty(), qPrintable(*error));
        write([](LibraryStore &store) {
            Artist artist;
            artist.id = QStringLiteral("ar");
            artist.name = QStringLiteral("Artist");
            Album album;
            album.id = QStringLiteral("al");
            album.name = QStringLiteral("Album");
            album.artistId = QStringLiteral("ar");
            album.songCount = 5;
            album.durationMs = 50'000;
            const QStringList ids = {QStringLiteral("s1"), QStringLiteral("s2"), QStringLiteral("s3"), QStringLiteral("s4"), QStringLiteral("s5")};
            QList<Song> songs;
            for (const QString &id : ids) {
                songs.append(makeSong(id));
            }
            OfflineStore offline(store);
            return store.upsertArtists({artist}, 1) && store.upsertAlbums({album}, 1) && store.upsertSongs(songs, 1)
                && offline.pin(PinKind::Album, QStringLiteral("al"), QStringLiteral("Album"), QString(), ids) && offline.recordFinished(finished(QStringLiteral("s1")))
                && offline.recordFinished(finished(QStringLiteral("s2")));
        });
    }

    void onlyTheReadySongsAreListedAndCounted()
    {
        LibraryModel model;
        QAbstractItemModelTester tester(&model);
        model.setEntity(QStringLiteral("song"));
        model.setAlbumId(QStringLiteral("al"));
        model.setPlayableOnly(true);
        QVERIFY(model.playableOnly());
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.rowCount(), 2);
        QCOMPARE(model.totalCount(), 2);
        QCOMPARE(model.item(0).value<Song>().id, QStringLiteral("s1"));
        QCOMPARE(model.item(1).value<Song>().id, QStringLiteral("s2"));
    }

    void anAlbumHasTheCountsOfItsReadySongs()
    {
        LibraryModel model;
        model.setEntity(QStringLiteral("album"));
        model.setPlayableOnly(true);
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.totalCount(), 1);
        QCOMPARE(model.item(0).value<Album>().songCount, 2);
        QCOMPARE(model.item(0).value<Album>().durationMs, 20'000);
    }

    void theSetterReloadsTheModelAndSendsItsSignals()
    {
        LibraryModel model;
        QAbstractItemModelTester tester(&model);
        QSignalSpy changed(&model, &LibraryModel::playableOnlyChanged);
        QSignalSpy filter(&model, &LibraryModel::filterChanged);
        model.setEntity(QStringLiteral("song"));
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.totalCount(), 5);

        model.setPlayableOnly(true);
        QCOMPARE(changed.size(), 1);
        QCOMPARE(filter.size(), 1);
        QCOMPARE(model.totalCount(), -1); // The model reloads.
        loadAll(model);
        QCOMPARE(model.totalCount(), 2);

        model.setPlayableOnly(true); // No change, no signal.
        QCOMPARE(changed.size(), 1);

        model.setPlayableOnly(false);
        QCOMPARE(changed.size(), 2);
        loadAll(model);
        QCOMPARE(model.totalCount(), 5);
    }

    void theModelShowsAFileThatBecomesReadyAfterTheLibraryChanged()
    {
        LibraryModel model;
        model.setEntity(QStringLiteral("song"));
        model.setPlayableOnly(true);
        model.setLibrary(&m_service);
        loadAll(model);
        QCOMPARE(model.rowCount(), 2);

        write([](LibraryStore &store) {
            return OfflineStore(store).recordFinished(finished(QStringLiteral("s3")));
        });
        m_service.notifyChanged();
        QTRY_COMPARE_WITH_TIMEOUT(model.totalCount(), 3, 10'000);
        loadAll(model);
        QCOMPARE(model.rowCount(), 3);
    }
};

QTEST_GUILESS_MAIN(TestPlayableModel)
#include "tst_playablemodel.moc"
