// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/queue/shuffle.h"

#include <QSet>
#include <QTest>

using namespace Araeplay;

namespace
{
Song makeSong(const QString &id, const QString &albumId, int disc, int track)
{
    Song song;
    song.id = id;
    song.albumId = albumId;
    song.discNumber = disc;
    song.trackNumber = track;
    return song;
}

/// Three albums with three songs each. The list has the songs of the albums mixed.
QList<Song> albums()
{
    QList<Song> songs;
    for (int track = 3; track >= 1; --track) {
        for (const QString &album : {QStringLiteral("x"), QStringLiteral("y"), QStringLiteral("z")}) {
            songs.append(makeSong(album + QString::number(track), album, 1, track));
        }
    }
    return songs;
}
} // namespace

class TestShuffle : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void everyStyleGivesAPermutation_data()
    {
        QTest::addColumn<PlaybackModes::ShuffleStyle>("style");
        QTest::newRow("random") << PlaybackModes::ShuffleRandom;
        QTest::newRow("album") << PlaybackModes::ShuffleByAlbum;
        QTest::newRow("weighted") << PlaybackModes::ShuffleWeighted;
    }

    void everyStyleGivesAPermutation()
    {
        QFETCH(PlaybackModes::ShuffleStyle, style);
        QRandomGenerator random(5);
        const QList<Song> songs = albums();
        const QList<int> order = shuffledOrder(songs, style, random);
        QCOMPARE(order.size(), songs.size());
        QCOMPARE(QSet<int>(order.begin(), order.end()).size(), songs.size());
        QVERIFY(shuffledOrder({}, style, random).isEmpty());
        QCOMPARE(shuffledOrder({songs.first()}, style, random), QList<int>{0});
    }

    void randomOrderFollowsTheSeed()
    {
        const QList<Song> songs = albums();
        QRandomGenerator first(9);
        QRandomGenerator second(9);
        const QList<int> order = shuffledOrder(songs, PlaybackModes::ShuffleRandom, first);
        QCOMPARE(shuffledOrder(songs, PlaybackModes::ShuffleRandom, second), order);
        QList<int> identity(songs.size());
        std::iota(identity.begin(), identity.end(), 0);
        QVERIFY(order != identity);
    }

    void albumOrderKeepsAlbumsTogetherInTrackOrder()
    {
        const QList<Song> songs = albums();
        QSet<QString> firstAlbums;
        for (quint32 seed = 1; seed <= 30; ++seed) {
            QRandomGenerator random(seed);
            const QList<int> order = shuffledOrder(songs, PlaybackModes::ShuffleByAlbum, random);
            QStringList ids;
            for (const int index : order) {
                ids.append(songs.at(index).id);
            }
            for (int block = 0; block < 3; ++block) {
                const QString album = ids.at(block * 3).left(1);
                QCOMPARE(ids.mid(block * 3, 3), (QStringList{album + QLatin1Char('1'), album + QLatin1Char('2'), album + QLatin1Char('3')}));
            }
            firstAlbums.insert(ids.first().left(1));
        }
        // The album order is random: every album comes first in some run.
        QCOMPARE(firstAlbums.size(), 3);
    }

    void albumOrderSortsByDiscThenTrack()
    {
        const QList<Song> songs{makeSong(QStringLiteral("d2t1"), QStringLiteral("a"), 2, 1),
                                makeSong(QStringLiteral("d1t2"), QStringLiteral("a"), 1, 2),
                                makeSong(QStringLiteral("d1t1"), QStringLiteral("a"), 1, 1)};
        QRandomGenerator random(1);
        const QList<int> order = shuffledOrder(songs, PlaybackModes::ShuffleByAlbum, random);
        QCOMPARE(order, (QList<int>{2, 1, 0}));
    }

    void songsWithoutAlbumAreSeparateGroups()
    {
        QList<Song> songs;
        for (int i = 0; i < 6; ++i) {
            songs.append(makeSong(QString::number(i), QString(), 0, 0));
        }
        QSet<QList<int>> orders;
        for (quint32 seed = 1; seed <= 20; ++seed) {
            QRandomGenerator random(seed);
            orders.insert(shuffledOrder(songs, PlaybackModes::ShuffleByAlbum, random));
        }
        // Each song is a group of its own, so the orders differ. One group would always give the same order.
        QVERIFY(orders.size() > 1);
    }

    void weightRisesWithRatingAndStarAndFallsWithPlays()
    {
        Song plain;
        Song rated = plain;
        rated.rating = 5;
        Song starred = plain;
        starred.starredAt = QStringLiteral("2026-01-01T00:00:00Z");
        Song played = plain;
        played.playCount = 50;
        QVERIFY(shuffleWeight(plain) > 0);
        QVERIFY(shuffleWeight(rated) > shuffleWeight(plain));
        QVERIFY(shuffleWeight(starred) > shuffleWeight(plain));
        QVERIFY(shuffleWeight(played) < shuffleWeight(plain));
        QVERIFY(shuffleWeight(played) > 0);
        // Bad data does not give a weight of zero or less.
        Song bad;
        bad.rating = -3;
        bad.playCount = -10;
        QVERIFY(shuffleWeight(bad) > 0);
    }

    void weightedOrderPrefersLikedSongsWithFewPlays()
    {
        Song liked = makeSong(QStringLiteral("liked"), QStringLiteral("a"), 1, 1);
        liked.rating = 5;
        liked.starredAt = QStringLiteral("2026-01-01T00:00:00Z");
        Song worn = makeSong(QStringLiteral("worn"), QStringLiteral("a"), 1, 2);
        worn.playCount = 200;
        const QList<Song> songs{worn, liked};
        QRandomGenerator random(11);
        int likedFirst = 0;
        constexpr int runs = 1000;
        for (int i = 0; i < runs; ++i) {
            likedFirst += shuffledOrder(songs, PlaybackModes::ShuffleWeighted, random).first() == 1 ? 1 : 0;
        }
        QVERIFY2(likedFirst > runs * 9 / 10, qPrintable(QString::number(likedFirst)));
        // The song that is not liked still comes first now and then.
        QVERIFY(likedFirst < runs);
    }
};

QTEST_APPLESS_MAIN(TestShuffle)
#include "tst_shuffle.moc"
