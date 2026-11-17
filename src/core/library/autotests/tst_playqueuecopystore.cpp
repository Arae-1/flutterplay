// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/playqueuecopystore.h"

#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

namespace
{
Song songWithId(const QString &id)
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("Title ") + id;
    return song;
}

QStringList idsOf(const QList<Song> &songs)
{
    QStringList ids;
    for (const Song &song : songs) {
        ids.append(song.id);
    }
    return ids;
}
} // namespace

class TestPlayQueueCopyStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void nothingIsStoredAtFirst()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        const PlayQueueCopy copy = PlayQueueCopyStore(library).load();
        QVERIFY(copy.isEmpty());
        QCOMPARE(copy.savedAtMs, 0);
    }

    void aSavedCopyComesBackAndTheLastSaveWins()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayQueueCopyStore store(library);
        QVERIFY(store.save(PlayQueueCopy{{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("a")}, 2, 1234, 99}));
        QVERIFY(store.save(PlayQueueCopy{{QStringLiteral("x"), QStringLiteral("y")}, 1, 4321, 100}));
        const PlayQueueCopy copy = store.load();
        QCOMPARE(copy.songIds, (QStringList{QStringLiteral("x"), QStringLiteral("y")}));
        QCOMPARE(copy.currentIndex, 1);
        QCOMPARE(copy.positionMs, 4321);
        QCOMPARE(copy.savedAtMs, 100);
    }

    void anEmptyQueueRemovesTheCopy()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayQueueCopyStore store(library);
        QVERIFY(store.save(PlayQueueCopy{{QStringLiteral("a")}, 0, 0, 1}));
        QVERIFY(store.save(PlayQueueCopy()));
        QVERIFY(store.load().isEmpty());
    }

    void theCopyStaysAfterANewStart()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore library;
            QVERIFY(library.open(path));
            QVERIFY(PlayQueueCopyStore(library).save(PlayQueueCopy{{QStringLiteral("a"), QStringLiteral("b")}, 1, 77, 5}));
        }
        LibraryStore library;
        QVERIFY(library.open(path));
        const PlayQueueCopy copy = PlayQueueCopyStore(library).load();
        QCOMPARE(copy.songIds, (QStringList{QStringLiteral("a"), QStringLiteral("b")}));
        QCOMPARE(copy.currentIndex, 1);
        QCOMPARE(copy.positionMs, 77);
    }

    void aRowThatIsNotValidGivesAnEmptyCopy()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        QVERIFY(QSqlQuery(library.connection()).exec(QStringLiteral("INSERT INTO play_queue_copy VALUES(1, 'not json', 0, 0, 1)")));
        QVERIFY(PlayQueueCopyStore(library).load().isEmpty());
        QVERIFY(QSqlQuery(library.connection()).exec(QStringLiteral("UPDATE play_queue_copy SET song_ids = '[\"a\", 5]'")));
        QVERIFY(PlayQueueCopyStore(library).load().isEmpty());
    }

    void theQueueKeepsTheOrderTheDuplicatesAndTheCurrentSong()
    {
        const QList<Song> known{songWithId(QStringLiteral("a")), songWithId(QStringLiteral("b")), songWithId(QStringLiteral("c"))};
        const PlayQueueCopy copy{{QStringLiteral("b"), QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}, 2, 900, 1};
        const ServerPlayQueue queue = PlayQueueCopyStore::toQueue(copy, known);
        QCOMPARE(idsOf(queue.songs), copy.songIds);
        QCOMPARE(queue.currentIndex, 2);
        QCOMPARE(queue.positionMs, 900);
    }

    void unknownSongsAreLeftOutAndTheCurrentIndexFollows()
    {
        const QList<Song> known{songWithId(QStringLiteral("a")), songWithId(QStringLiteral("c"))};
        // The current song "c" stays: its index moves from 3 to 1.
        ServerPlayQueue queue = PlayQueueCopyStore::toQueue(PlayQueueCopy{{QStringLiteral("x"), QStringLiteral("a"), QStringLiteral("y"), QStringLiteral("c")}, 3, 50, 1}, known);
        QCOMPARE(idsOf(queue.songs), (QStringList{QStringLiteral("a"), QStringLiteral("c")}));
        QCOMPARE(queue.currentIndex, 1);
        QCOMPARE(queue.positionMs, 50);
        // The current song "y" is left out: the next kept song "c" is current, at position 0.
        queue = PlayQueueCopyStore::toQueue(PlayQueueCopy{{QStringLiteral("x"), QStringLiteral("a"), QStringLiteral("y"), QStringLiteral("c")}, 2, 50, 1}, known);
        QCOMPARE(queue.currentIndex, 1);
        QCOMPARE(queue.positionMs, 0);
        // No kept song after the current song: the last kept song is current.
        queue = PlayQueueCopyStore::toQueue(PlayQueueCopy{{QStringLiteral("a"), QStringLiteral("c"), QStringLiteral("z")}, 2, 50, 1}, known);
        QCOMPARE(queue.currentIndex, 1);
        QCOMPARE(queue.positionMs, 0);
    }

    void aQueueWithoutKnownSongsIsEmpty()
    {
        const ServerPlayQueue queue = PlayQueueCopyStore::toQueue(PlayQueueCopy{{QStringLiteral("x")}, 0, 5, 1}, {});
        QVERIFY(queue.songs.isEmpty());
        QCOMPARE(queue.currentIndex, -1);
    }
};

QTEST_GUILESS_MAIN(TestPlayQueueCopyStore)
#include "tst_playqueuecopystore.moc"
