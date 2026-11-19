// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lyrics.h"

#include <QTest>

using namespace Araeplay;

class TestLyrics : public QObject
{
    Q_OBJECT

private:
    static Lyrics lyricsWith(const QString &text)
    {
        Lyrics lyrics;
        lyrics.lines = {{0, text}};
        return lyrics;
    }

private Q_SLOTS:
    void noLinesGiveNoIndex()
    {
        QCOMPARE(currentLineIndex({}, 5'000), -1);
    }

    void positionBeforeTheFirstLine()
    {
        const QList<LyricLine> lines{{1'000, QStringLiteral("A")}, {2'000, QStringLiteral("B")}};
        QCOMPARE(currentLineIndex(lines, 0), -1);
        QCOMPARE(currentLineIndex(lines, 999), -1);
    }

    void positionAtAndAfterLines()
    {
        const QList<LyricLine> lines{{1'000, QStringLiteral("A")}, {2'000, QStringLiteral("B")}, {5'000, QStringLiteral("C")}};
        QCOMPARE(currentLineIndex(lines, 1'000), 0);
        QCOMPARE(currentLineIndex(lines, 1'999), 0);
        QCOMPARE(currentLineIndex(lines, 2'000), 1);
        QCOMPARE(currentLineIndex(lines, 4'999), 1);
        QCOMPARE(currentLineIndex(lines, 5'000), 2);
        QCOMPARE(currentLineIndex(lines, 9'999'999), 2);
    }

    void equalStartsGiveTheLastLine()
    {
        const QList<LyricLine> lines{{1'000, QStringLiteral("A")}, {1'000, QStringLiteral("B")}, {3'000, QStringLiteral("C")}};
        QCOMPARE(currentLineIndex(lines, 1'000), 1);
    }

    void firstLineAtZero()
    {
        const QList<LyricLine> lines{{0, QStringLiteral("A")}, {1'000, QStringLiteral("B")}};
        QCOMPARE(currentLineIndex(lines, 0), 0);
    }

    void cacheKeepsLyricsAndNone()
    {
        LyricsCache cache;
        std::optional<Lyrics> value;
        QVERIFY(!cache.lookup(QStringLiteral("a"), &value));
        cache.insert(QStringLiteral("a"), lyricsWith(QStringLiteral("text")));
        cache.insert(QStringLiteral("b"), std::nullopt);
        QVERIFY(cache.lookup(QStringLiteral("a"), &value));
        QVERIFY(value.has_value());
        QCOMPARE(value->lines.constFirst().text, QStringLiteral("text"));
        // "None" is an entry: the lookup succeeds and the value is empty.
        QVERIFY(cache.lookup(QStringLiteral("b"), &value));
        QVERIFY(!value.has_value());
    }

    void cacheIsBoundedAndRemovesTheLeastRecentlyUsed()
    {
        LyricsCache cache(3);
        for (const QString &id : {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")}) {
            cache.insert(id, lyricsWith(id));
        }
        std::optional<Lyrics> value;
        QVERIFY(cache.lookup(QStringLiteral("a"), &value)); // "a" is the newest now.
        cache.insert(QStringLiteral("d"), std::nullopt);
        QCOMPARE(cache.size(), 3);
        QVERIFY(!cache.lookup(QStringLiteral("b"), &value));
        QVERIFY(cache.lookup(QStringLiteral("a"), &value));
        QVERIFY(cache.lookup(QStringLiteral("c"), &value));
        QVERIFY(cache.lookup(QStringLiteral("d"), &value));
    }

    void defaultCapacityIsFifty()
    {
        LyricsCache cache;
        for (int i = 0; i < 80; ++i) {
            cache.insert(QString::number(i), std::nullopt);
        }
        QCOMPARE(cache.size(), 50);
        QCOMPARE(cache.capacity(), 50);
    }

    void clearRemovesEverything()
    {
        LyricsCache cache;
        cache.insert(QStringLiteral("a"), std::nullopt);
        cache.clear();
        std::optional<Lyrics> value;
        QVERIFY(!cache.lookup(QStringLiteral("a"), &value));
        QCOMPARE(cache.size(), 0);
    }

    void hasWordTimingChecksSyncedAndCues()
    {
        Lyrics empty;
        QVERIFY(!empty.hasWordTiming());

        Lyrics syncedWithoutCues;
        syncedWithoutCues.synced = true;
        syncedWithoutCues.lines = {{1'000, QStringLiteral("Line")}};
        QVERIFY(!syncedWithoutCues.hasWordTiming());

        Lyrics unsyncedWithCues;
        unsyncedWithCues.synced = false;
        unsyncedWithCues.lines = {{0, QStringLiteral("Line"), {{0, 500, QStringLiteral("Line")}}}};
        QVERIFY(!unsyncedWithCues.hasWordTiming());

        Lyrics syncedWithCues;
        syncedWithCues.synced = true;
        syncedWithCues.lines = {{1'000, QStringLiteral("Plain")}, {2'000, QStringLiteral("Word"), {{2'000, 2'500, QStringLiteral("Word")}}}};
        QVERIFY(syncedWithCues.hasWordTiming());
    }
};

QTEST_APPLESS_MAIN(TestLyrics)
#include "tst_lyrics.moc"
