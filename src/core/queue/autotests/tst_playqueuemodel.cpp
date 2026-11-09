// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/playqueuemodel.h"

#include <QAbstractItemModelTester>
#include <QSet>
#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;

namespace
{
/// A list of one-letter ids from a text, for example "abc".
QStringList ids(const QString &letters)
{
    QStringList result;
    for (const QChar letter : letters) {
        result.append(QString(letter));
    }
    return result;
}

QList<Song> makeSongs(const QStringList &ids)
{
    QList<Song> songs;
    for (const QString &id : ids) {
        Song song;
        song.id = id;
        song.title = QStringLiteral("Title ") + id;
        songs.append(song);
    }
    return songs;
}

QStringList idsOf(const PlayQueueModel &queue)
{
    QStringList ids;
    for (const Song &song : queue.songs()) {
        ids.append(song.id);
    }
    return ids;
}

QString currentId(const PlayQueueModel &queue)
{
    return queue.currentSong().id;
}

/// Follow the play order from the current song to its end. Returns the ids, the current song first.
QStringList walkForward(PlayQueueModel &queue)
{
    QStringList ids{currentId(queue)};
    while (queue.goToNext()) {
        ids.append(currentId(queue));
    }
    return ids;
}
} // namespace

class TestPlayQueueModel : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void currentEntryIdIsUniqueForEachEntryAndStable()
    {
        PlayQueueModel queue;
        QCOMPARE(queue.currentEntryId(), quint64(0));
        Song song;
        song.id = QStringLiteral("s");
        queue.append({song, song});
        const quint64 first = queue.currentEntryId();
        QVERIFY(first != 0);
        queue.setShuffle(true);
        QCOMPARE(queue.currentEntryId(), first);
        queue.setShuffle(false);
        queue.setCurrentIndex(1);
        QVERIFY(queue.currentEntryId() != first);
        queue.setCurrentIndex(0);
        QCOMPARE(queue.currentEntryId(), first);
        queue.clear();
        QCOMPARE(queue.currentEntryId(), quint64(0));
    }

    void startsEmpty()
    {
        PlayQueueModel queue;
        QCOMPARE(queue.count(), 0);
        QCOMPARE(queue.currentIndex(), -1);
        QVERIFY(queue.currentSong().id.isEmpty());
        QCOMPARE(queue.nextIndex(), -1);
        QCOMPARE(queue.previousIndex(), -1);
        QVERIFY(!queue.goToNext());
    }

    void appendToEmptyQueueSelectsFirstSong()
    {
        PlayQueueModel queue;
        QSignalSpy currentSong(&queue, &PlayQueueModel::currentSongChanged);
        QSignalSpy content(&queue, &PlayQueueModel::contentChanged);
        queue.append(makeSongs({QStringLiteral("a"), QStringLiteral("b")}));
        QCOMPARE(queue.currentIndex(), 0);
        QCOMPARE(currentId(queue), QStringLiteral("a"));
        QCOMPARE(currentSong.count(), 1);
        QCOMPARE(content.count(), 1);
    }

    void replaceAnnouncesTheSongBeforeTheViewsGetTheReset()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("x")}));
        QStringList events;
        QStringList idsAtAnnouncement;
        connect(&queue, &QAbstractItemModel::modelAboutToBeReset, this, [&]() { events << QStringLiteral("about to reset"); });
        connect(&queue, &PlayQueueModel::currentSongChanged, this, [&]() {
            events << QStringLiteral("song");
            idsAtAnnouncement = idsOf(queue);
        });
        connect(&queue, &QAbstractItemModel::modelReset, this, [&]() { events << QStringLiteral("reset"); });
        connect(&queue, &PlayQueueModel::contentChanged, this, [&]() { events << QStringLiteral("content"); });

        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 1);

        // The player starts the audio from the signal. The views build their rows at the reset, which takes long on a slow machine.
        QCOMPARE(events, (QStringList{QStringLiteral("about to reset"), QStringLiteral("song"), QStringLiteral("reset"), QStringLiteral("content")}));
        // The listener sees the new queue already.
        QCOMPARE(idsAtAnnouncement, (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}));
        QCOMPARE(currentId(queue), QStringLiteral("b"));
    }

    void replaceReplacesTheRowsInOneReset()
    {
        PlayQueueModel queue;
        QSignalSpy resets(&queue, &QAbstractItemModel::modelReset);
        QSignalSpy inserts(&queue, &QAbstractItemModel::rowsInserted);
        QSignalSpy removes(&queue, &QAbstractItemModel::rowsRemoved);
        QList<Song> songs;
        for (int i = 0; i < 200; ++i) {
            songs.append(makeSongs({QString::number(i)}).first());
        }
        queue.replace(songs, 0);
        QCOMPARE(resets.count(), 1);
        QCOMPARE(inserts.count(), 0);
        QCOMPARE(removes.count(), 0);
        QCOMPARE(queue.count(), 200);
    }

    void appendToEmptyQueueAnnouncesTheSongBeforeTheRows()
    {
        PlayQueueModel queue;
        QStringList events;
        connect(&queue, &PlayQueueModel::currentSongChanged, this, [&]() { events << QStringLiteral("song"); });
        connect(&queue, &QAbstractItemModel::rowsInserted, this, [&]() { events << QStringLiteral("rows"); });
        queue.append(makeSongs({QStringLiteral("a"), QStringLiteral("b")}));
        QCOMPARE(events, (QStringList{QStringLiteral("song"), QStringLiteral("rows")}));
    }

    void appendKeepsCurrentSong()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("a")}));
        QSignalSpy currentSong(&queue, &PlayQueueModel::currentSongChanged);
        queue.append(makeSongs({QStringLiteral("b"), QStringLiteral("c")}));
        QCOMPARE(idsOf(queue), (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}));
        QCOMPARE(currentId(queue), QStringLiteral("a"));
        QCOMPARE(currentSong.count(), 0);
    }

    void playNextGoesAfterCurrentSong()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("a"), QStringLiteral("b")}));
        queue.playNext(makeSongs({QStringLiteral("x"), QStringLiteral("y")}));
        QCOMPARE(idsOf(queue), (QStringList{QStringLiteral("a"), QStringLiteral("x"), QStringLiteral("y"), QStringLiteral("b")}));
        QCOMPARE(currentId(queue), QStringLiteral("a"));
        QCOMPARE(queue.nextIndex(), 1);
    }

    void playNextInEmptyQueueSelectsSong()
    {
        PlayQueueModel queue;
        queue.playNext(makeSongs({QStringLiteral("x")}));
        QCOMPARE(currentId(queue), QStringLiteral("x"));
    }

    void insertBeforeCurrentKeepsCurrentSong()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 2);
        queue.playNext(makeSongs({QStringLiteral("x")}));
        QCOMPARE(currentId(queue), QStringLiteral("c"));
        QCOMPARE(queue.currentIndex(), 2);
    }

    void replaceSetsCurrentSong()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("old")}));
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 1);
        QCOMPARE(idsOf(queue), (QStringList{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}));
        QCOMPARE(queue.currentIndex(), 1);
        queue.replace(makeSongs({QStringLiteral("a")}), 7);
        QCOMPARE(queue.currentIndex(), 0);
        queue.replace({});
        QCOMPARE(queue.currentIndex(), -1);
    }

    void removeBeforeCurrentKeepsCurrentSong()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 2);
        QSignalSpy currentSong(&queue, &PlayQueueModel::currentSongChanged);
        QVERIFY(queue.removeAt(0));
        QCOMPARE(currentId(queue), QStringLiteral("c"));
        QCOMPARE(queue.currentIndex(), 1);
        QCOMPARE(currentSong.count(), 0);
    }

    void removeCurrentSelectsNextSong()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 1);
        QSignalSpy currentSong(&queue, &PlayQueueModel::currentSongChanged);
        QVERIFY(queue.removeAt(1));
        QCOMPARE(currentId(queue), QStringLiteral("c"));
        QCOMPARE(queue.currentIndex(), 1);
        QCOMPARE(currentSong.count(), 1);
    }

    void removeLastCurrentSelectsPreviousSong()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b")}), 1);
        QVERIFY(queue.removeAt(1));
        QCOMPARE(currentId(queue), QStringLiteral("a"));
    }

    void removeOnlySongEmptiesQueue()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("a")}));
        QSignalSpy currentSong(&queue, &PlayQueueModel::currentSongChanged);
        QVERIFY(queue.removeAt(0));
        QCOMPARE(queue.currentIndex(), -1);
        QCOMPARE(currentSong.count(), 1);
    }

    void removeOutsideQueueFails()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("a")}));
        QVERIFY(!queue.removeAt(3));
        QVERIFY(!queue.removeAt(-1));
    }

    void removeUsesTheEntryNotTheSongId()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("a")}), 2);
        QVERIFY(queue.removeAt(0));
        QCOMPARE(idsOf(queue), (QStringList{QStringLiteral("b"), QStringLiteral("a")}));
        QCOMPARE(queue.currentIndex(), 1);
    }

    void moveKeepsCurrentSong_data()
    {
        QTest::addColumn<int>("from");
        QTest::addColumn<int>("to");
        QTest::addColumn<int>("current");
        QTest::addColumn<QStringList>("expected");

        QTest::newRow("current down") << 1 << 3 << 1 << ids(QStringLiteral("acdb"));
        QTest::newRow("before to after current") << 0 << 2 << 1 << ids(QStringLiteral("bcad"));
        QTest::newRow("after to before current") << 3 << 0 << 1 << ids(QStringLiteral("dabc"));
        QTest::newRow("before to before current") << 0 << 0 << 1 << ids(QStringLiteral("abcd"));
        QTest::newRow("current up") << 2 << 0 << 2 << ids(QStringLiteral("cabd"));
    }

    void moveKeepsCurrentSong()
    {
        QFETCH(int, from);
        QFETCH(int, to);
        QFETCH(int, current);
        QFETCH(QStringList, expected);

        PlayQueueModel queue;
        QAbstractItemModelTester tester(&queue);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")}), current);
        const QString before = currentId(queue);
        QVERIFY(queue.move(from, to));
        QCOMPARE(idsOf(queue), expected);
        QCOMPARE(currentId(queue), before);
        QCOMPARE(queue.songAt(queue.currentIndex()).id, before);
    }

    void moveOutsideQueueFails()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("a"), QStringLiteral("b")}));
        QVERIFY(!queue.move(0, 2));
        QVERIFY(!queue.move(-1, 0));
    }

    void clearEmptiesQueue()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("a"), QStringLiteral("b")}));
        QSignalSpy count(&queue, &PlayQueueModel::countChanged);
        queue.clear();
        QCOMPARE(queue.count(), 0);
        QCOMPARE(queue.currentIndex(), -1);
        QCOMPARE(count.count(), 1);
    }

    void setCurrentIndexChecksRange()
    {
        PlayQueueModel queue;
        queue.append(makeSongs({QStringLiteral("a"), QStringLiteral("b")}));
        QVERIFY(queue.setCurrentIndex(1));
        QCOMPARE(currentId(queue), QStringLiteral("b"));
        QVERIFY(!queue.setCurrentIndex(2));
        QCOMPARE(currentId(queue), QStringLiteral("b"));
    }

    void rolesGiveSongFieldsAndCurrentFlag()
    {
        PlayQueueModel queue;
        QAbstractItemModelTester tester(&queue);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b")}), 1);
        const QHash<int, QByteArray> names = queue.roleNames();
        const int title = names.key("title");
        const int isCurrent = names.key("isCurrent");
        QVERIFY(title != 0);
        QVERIFY(isCurrent != 0);
        QCOMPARE(queue.data(queue.index(0), title).toString(), QStringLiteral("Title a"));
        QCOMPARE(queue.data(queue.index(0), isCurrent).toBool(), false);
        QCOMPARE(queue.data(queue.index(1), isCurrent).toBool(), true);

        QSignalSpy changed(&queue, &QAbstractItemModel::dataChanged);
        queue.setCurrentIndex(0);
        QCOMPARE(changed.count(), 2);
        QCOMPARE(queue.data(queue.index(0), isCurrent).toBool(), true);
        QCOMPARE(queue.data(queue.index(1), isCurrent).toBool(), false);
    }

    void repeatModesDecideAtTheEnd()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 2);
        QCOMPARE(queue.nextIndex(), -1);
        QCOMPARE(queue.previousIndex(), 1);

        queue.setRepeat(PlayQueueModel::RepeatAll);
        QCOMPARE(queue.nextIndex(), 0);
        queue.setCurrentIndex(0);
        QCOMPARE(queue.previousIndex(), 2);

        // Repeat one does not change the choice of the next song. The player handles it.
        queue.setRepeat(PlayQueueModel::RepeatOne);
        QCOMPARE(queue.nextIndex(), 1);
        queue.setCurrentIndex(2);
        QCOMPARE(queue.nextIndex(), -1);

        queue.setRepeat(PlayQueueModel::RepeatOff);
        queue.setCurrentIndex(0);
        QCOMPARE(queue.previousIndex(), -1);
    }

    void goToNextAndPreviousFollowTheRows()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 0);
        QVERIFY(queue.goToNext());
        QCOMPARE(currentId(queue), QStringLiteral("b"));
        QVERIFY(queue.goToNext());
        QVERIFY(!queue.goToNext());
        QCOMPARE(currentId(queue), QStringLiteral("c"));
        QVERIFY(queue.goToPrevious());
        QCOMPARE(currentId(queue), QStringLiteral("b"));
    }

    void shuffleKeepsRowsAndPlaysEverySongOnce()
    {
        PlayQueueModel queue;
        QAbstractItemModelTester tester(&queue);
        queue.seedRandom(7);
        const QStringList ids{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d"), QStringLiteral("e"), QStringLiteral("f")};
        queue.replace(makeSongs(ids), 2);
        queue.setShuffle(true);
        QCOMPARE(idsOf(queue), ids);
        QCOMPARE(currentId(queue), QStringLiteral("c"));

        const QStringList walked = walkForward(queue);
        QCOMPARE(walked.size(), ids.size());
        QCOMPARE(walked.first(), QStringLiteral("c"));
        QCOMPARE(QSet<QString>(walked.begin(), walked.end()).size(), ids.size());
        // The walk back reverses the walk forward.
        QStringList back{currentId(queue)};
        while (queue.goToPrevious()) {
            back.append(currentId(queue));
        }
        QCOMPARE(QStringList(back.crbegin(), back.crend()), walked);
    }

    void shuffleOffGivesRowOrderAgain()
    {
        PlayQueueModel queue;
        queue.seedRandom(3);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")}), 1);
        queue.setShuffle(true);
        queue.setShuffle(false);
        QCOMPARE(walkForward(queue), (QStringList{QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")}));
    }

    void shuffleRepeatAllWrapsToTheFirstSong()
    {
        PlayQueueModel queue;
        queue.seedRandom(11);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 0);
        queue.setShuffle(true);
        queue.setRepeat(PlayQueueModel::RepeatAll);
        // Without repeat the walk would end here. With repeat all it goes on with the first song of the play order.
        QStringList walked{currentId(queue)};
        for (int i = 0; i < 3; ++i) {
            QVERIFY(queue.goToNext());
            walked.append(currentId(queue));
        }
        QCOMPARE(walked.size(), 4);
        QCOMPARE(walked.last(), walked.first());
        QCOMPARE(QSet<QString>(walked.begin(), walked.end()).size(), 3);
    }

    void shuffleAppendedSongPlaysBeforeTheEnd()
    {
        PlayQueueModel queue;
        queue.seedRandom(5);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}), 0);
        queue.setShuffle(true);
        queue.append(makeSongs({QStringLiteral("x")}));
        const QStringList walked = walkForward(queue);
        QCOMPARE(walked.size(), 4);
        QVERIFY(walked.contains(QStringLiteral("x")));
    }

    void shufflePlayNextIsTheNextSong()
    {
        PlayQueueModel queue;
        queue.seedRandom(9);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")}), 0);
        queue.setShuffle(true);
        queue.playNext(makeSongs({QStringLiteral("x"), QStringLiteral("y")}));
        QVERIFY(queue.goToNext());
        QCOMPARE(currentId(queue), QStringLiteral("x"));
        QVERIFY(queue.goToNext());
        QCOMPARE(currentId(queue), QStringLiteral("y"));
    }

    void shuffleJumpKeepsUnplayedSongsAndHistory()
    {
        PlayQueueModel queue;
        queue.seedRandom(13);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d"), QStringLiteral("e")}), 0);
        queue.setShuffle(true);
        QVERIFY(queue.goToNext());
        const QString second = currentId(queue);
        // The user picks a song that is far away in the play order.
        int pick = -1;
        for (int row = 0; row < queue.count(); ++row) {
            if (queue.songAt(row).id != QStringLiteral("a") && queue.songAt(row).id != second) {
                pick = row;
            }
        }
        const QString picked = queue.songAt(pick).id;
        QVERIFY(queue.setCurrentIndex(pick));
        QVERIFY(queue.goToPrevious());
        QCOMPARE(currentId(queue), second);
        QVERIFY(queue.goToNext());
        QCOMPARE(currentId(queue), picked);
        // Every song plays once in the rest of the order.
        QCOMPARE(walkForward(queue).size(), 3);
    }

    void shuffleRemoveCurrentSelectsNextSongInOrder()
    {
        PlayQueueModel queue;
        queue.seedRandom(21);
        queue.replace(makeSongs({QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d")}), 0);
        queue.setShuffle(true);
        const int next = queue.nextIndex();
        const QString expected = queue.songAt(next).id;
        QVERIFY(queue.removeAt(queue.currentIndex()));
        QCOMPARE(currentId(queue), expected);
    }

    void shuffleByAlbumPlaysAlbumsInTrackOrder()
    {
        PlayQueueModel queue;
        QAbstractItemModelTester tester(&queue);
        queue.seedRandom(4);
        QList<Song> songs;
        for (int track = 2; track >= 1; --track) {
            for (const QString &album : {QStringLiteral("x"), QStringLiteral("y"), QStringLiteral("z")}) {
                Song song;
                song.id = album + QString::number(track);
                song.albumId = album;
                song.trackNumber = track;
                songs.append(song);
            }
        }
        queue.modes()->setShuffleStyle(PlaybackModes::ShuffleByAlbum);
        queue.replace(songs, 0);
        queue.setShuffle(true);
        // The current song goes first. The other albums follow, each in track order.
        const QStringList walked = walkForward(queue);
        QCOMPARE(walked.size(), 6);
        QCOMPARE(walked.first(), QStringLiteral("x2"));
        const QStringList rest = walked.mid(1);
        // The songs of each other album come together, in the order of the tracks.
        for (const QString &album : {QStringLiteral("y"), QStringLiteral("z")}) {
            QCOMPARE(rest.indexOf(album + QLatin1Char('2')), rest.indexOf(album + QLatin1Char('1')) + 1);
        }
    }

    void changeOfShuffleStyleBuildsANewOrderAndKeepsTheCurrentSong()
    {
        QList<Song> songs;
        for (int i = 0; i < 12; ++i) {
            Song song;
            song.id = QString::number(i);
            song.albumId = QString::number(i / 4);
            song.trackNumber = i % 4;
            songs.append(song);
        }
        // Two queues with the same seed get the same shuffle. Only the second one changes its style.
        PlayQueueModel unchanged;
        unchanged.seedRandom(8);
        unchanged.replace(songs, 5);
        unchanged.setShuffle(true);
        PlayQueueModel changed;
        changed.seedRandom(8);
        changed.replace(songs, 5);
        changed.setShuffle(true);
        changed.modes()->setShuffleStyle(PlaybackModes::ShuffleByAlbum);
        QCOMPARE(currentId(changed), QStringLiteral("5"));
        const QStringList after = walkForward(changed);
        QCOMPARE(after.first(), QStringLiteral("5"));
        QCOMPARE(QSet<QString>(after.begin(), after.end()).size(), 12);
        QVERIFY(after != walkForward(unchanged));
    }

    void styleDoesNotChangeTheRowsWithShuffleOff()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs(ids(QStringLiteral("abcd"))), 0);
        queue.modes()->setShuffleStyle(PlaybackModes::ShuffleByAlbum);
        QCOMPARE(walkForward(queue), ids(QStringLiteral("abcd")));
    }

    void updateSongChangesEveryEntryOfTheSongAndKeepsTheCurrentSong()
    {
        PlayQueueModel queue;
        queue.replace(makeSongs(ids(QStringLiteral("abca"))), 3);
        QSignalSpy currentSong(&queue, &PlayQueueModel::currentSongChanged);
        QSignalSpy currentData(&queue, &PlayQueueModel::currentSongDataChanged);
        QSignalSpy changed(&queue, &PlayQueueModel::dataChanged);
        queue.updateSong(QStringLiteral("a"), [](Song &song) {
            song.rating = 4;
        });
        // The same song is in rows 0 and 3, and row 3 is the current row.
        QCOMPARE(queue.songAt(0).rating, 4);
        QCOMPARE(queue.songAt(3).rating, 4);
        QCOMPARE(queue.songAt(1).rating, 0);
        QCOMPARE(changed.size(), 2);
        QCOMPARE(currentData.size(), 1);
        QCOMPARE(currentSong.size(), 0);
        QCOMPARE(queue.currentIndex(), 3);
        QCOMPARE(idsOf(queue), ids(QStringLiteral("abca")));

        // Another song than the current song: no signal about the current song.
        queue.updateSong(QStringLiteral("b"), [](Song &song) {
            song.starredAt = QStringLiteral("x");
        });
        QVERIFY(queue.songAt(1).isStarred());
        QCOMPARE(currentData.size(), 1);
        // A song that is not in the queue changes nothing.
        const int before = static_cast<int>(changed.size());
        queue.updateSong(QStringLiteral("z"), [](Song &) {});
        QCOMPARE(changed.size(), before);
    }

    // The songs that cannot play (the offline mode): the queue keeps them, and the order of play skips them.
    void theFilterSkipsSongsThatCannotPlayInBothDirections()
    {
        PlayQueueModel queue;
        queue.append(makeSongs(ids(QStringLiteral("abcde"))));
        QSignalSpy changed(&queue, &PlayQueueModel::playableChanged);
        queue.setPlayableFilter([](const Song &song) {
            return song.id != QStringLiteral("b") && song.id != QStringLiteral("c");
        });
        QCOMPARE(changed.count(), 1);
        QCOMPARE(queue.count(), 5); // The queue keeps all songs.
        QVERIFY(queue.isPlayable(0));
        QVERIFY(!queue.isPlayable(1));
        QVERIFY(!queue.isPlayable(99));

        int skipped = -1;
        QCOMPARE(queue.nextIndex(&skipped), 3);
        QCOMPARE(skipped, 2);
        QVERIFY(queue.goToNext());
        QCOMPARE(currentId(queue), QStringLiteral("d"));
        QCOMPARE(queue.previousIndex(&skipped), 0);
        QCOMPARE(skipped, 2);
        QVERIFY(queue.goToPrevious());
        QCOMPARE(currentId(queue), QStringLiteral("a"));

        queue.setPlayableFilter({});
        QCOMPARE(queue.nextIndex(&skipped), 1);
        QCOMPARE(skipped, 0);
    }

    void theFilterSkipsSongsAtTheEndOfTheQueueToo()
    {
        PlayQueueModel queue;
        queue.append(makeSongs(ids(QStringLiteral("abc"))));
        queue.setPlayableFilter([](const Song &song) {
            return song.id == QStringLiteral("a");
        });
        int skipped = 0;
        QCOMPARE(queue.nextIndex(&skipped), -1);
        QVERIFY(!queue.goToNext());
        QCOMPARE(currentId(queue), QStringLiteral("a"));
    }

    void repeatAllWrapsToTheFirstSongThatCanPlay()
    {
        PlayQueueModel queue;
        queue.append(makeSongs(ids(QStringLiteral("abcd"))));
        queue.setRepeat(PlayQueueModel::RepeatAll);
        queue.setPlayableFilter([](const Song &song) {
            return song.id == QStringLiteral("c") || song.id == QStringLiteral("d");
        });
        QVERIFY(queue.setCurrentIndex(3));
        int skipped = 0;
        QCOMPARE(queue.nextIndex(&skipped), 2); // The wrap passes a and b.
        QCOMPARE(skipped, 2);
        QCOMPARE(queue.previousIndex(&skipped), 2);
        QCOMPARE(skipped, 0);
        QVERIFY(queue.setCurrentIndex(2));
        QCOMPARE(queue.previousIndex(&skipped), 3); // The wrap passes b and a.
        QCOMPARE(skipped, 2);
    }

    void aQueueWithNoSongThatCanPlayHasNoNextSongAlsoWithRepeatAll()
    {
        PlayQueueModel queue;
        queue.append(makeSongs(ids(QStringLiteral("abc"))));
        queue.setRepeat(PlayQueueModel::RepeatAll);
        queue.setPlayableFilter([](const Song &) {
            return false;
        });
        QCOMPARE(queue.nextIndex(), -1);
        QCOMPARE(queue.previousIndex(), -1);
        // One song that can play and is the current song: repeat all gives the song itself.
        queue.setPlayableFilter([](const Song &song) {
            return song.id == QStringLiteral("a");
        });
        int skipped = 0;
        QCOMPARE(queue.nextIndex(&skipped), 0);
        QCOMPARE(skipped, 2);
    }

    void theShuffleOrderSkipsTheSongsThatCannotPlayAndVisitsTheOthersOnce()
    {
        PlayQueueModel queue;
        queue.seedRandom(7);
        queue.append(makeSongs(ids(QStringLiteral("abcdefgh"))));
        queue.setShuffle(true);
        queue.setPlayableFilter([](const Song &song) {
            return song.id != QStringLiteral("b") && song.id != QStringLiteral("e") && song.id != QStringLiteral("f");
        });
        QStringList visited{currentId(queue)};
        while (queue.goToNext()) {
            visited.append(currentId(queue));
        }
        for (const QString &blocked : {QStringLiteral("b"), QStringLiteral("e"), QStringLiteral("f")}) {
            QVERIFY(!visited.contains(blocked) || blocked == visited.first());
        }
        QSet<QString> unique(visited.begin(), visited.end());
        QCOMPARE(unique.size(), visited.size());
    }

    void refreshPlayableSendsTheSignal()
    {
        PlayQueueModel queue;
        QSignalSpy changed(&queue, &PlayQueueModel::playableChanged);
        queue.refreshPlayable();
        QCOMPARE(changed.count(), 1);
    }
};

QTEST_APPLESS_MAIN(TestPlayQueueModel)
#include "tst_playqueuemodel.moc"
