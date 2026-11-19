// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/lyrics/lrcparser.h"

#include <QTest>

using namespace Araeplay;

class TestLrcParser : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void parsesLinesAndIgnoresTags()
    {
        const QString text = QStringLiteral("[ar:Artist]\n[00:12.50] First line\n[01:02.5]Second line\nplain text\n");
        const QList<LyricLine> expected{{12'500, QStringLiteral("First line")}, {62'500, QStringLiteral("Second line")}};
        QCOMPARE(parseLrc(text), expected);
    }

    void handlesMilliseconds()
    {
        const QList<LyricLine> expected{{1'234, QStringLiteral("Text")}};
        QCOMPARE(parseLrc(QStringLiteral("[00:01.234]Text")), expected);
    }

    void expandsRepeatedTimeStampsAndSorts()
    {
        const QList<LyricLine> expected{{1'000, QStringLiteral("Chorus")}, {5'000, QStringLiteral("Verse")}, {9'000, QStringLiteral("Chorus")}};
        QCOMPARE(parseLrc(QStringLiteral("[00:05.00]Verse\n[00:01.00][00:09.00]Chorus")), expected);
    }

    void handlesTimeStampWithoutFraction()
    {
        const QList<LyricLine> expected{{83'000, QStringLiteral("Text")}};
        QCOMPARE(parseLrc(QStringLiteral("[01:23]Text")), expected);
    }

    void handlesMoreThanSixtyMinutesAndWindowsLineBreaks()
    {
        const QList<LyricLine> expected{{1'000, QStringLiteral("A")}, {2'000, QStringLiteral("B")}, {3'660'000, QStringLiteral("C")}};
        QCOMPARE(parseLrc(QStringLiteral("[00:01.00]A\r\n[00:02.00]B\r\n[61:00.00]C")), expected);
    }

    void emptyTextIsAGap()
    {
        const QList<LyricLine> expected{{1'000, QStringLiteral("A")}, {2'000, QString()}, {3'000, QStringLiteral("B")}};
        QCOMPARE(parseLrc(QStringLiteral("[00:01.00]A\n[00:02.00]\n[00:03.00]B")), expected);
    }

    void ignoresAllMetadataTags()
    {
        const QString text = QStringLiteral("[ti:Title]\n[ar:Artist]\n[al:Album]\n[by:Someone]\n[length: 03:20]\n[00:01.00]Only line");
        const QList<LyricLine> expected{{1'000, QStringLiteral("Only line")}};
        QCOMPARE(parseLrc(text), expected);
    }

    void positiveOffsetMakesLinesAppearSooner()
    {
        const QList<LyricLine> expected{{900, QStringLiteral("A")}, {2'900, QStringLiteral("B")}};
        QCOMPARE(parseLrc(QStringLiteral("[offset:+100]\n[00:01.00]A\n[00:03.00]B")), expected);
    }

    void negativeOffsetMakesLinesAppearLater()
    {
        const QList<LyricLine> expected{{1'250, QStringLiteral("A")}};
        QCOMPARE(parseLrc(QStringLiteral("[00:01.00]A\n[offset:-250]")), expected);
    }

    void offsetNeverGivesANegativeStart()
    {
        const QList<LyricLine> expected{{0, QStringLiteral("A")}, {500, QStringLiteral("B")}};
        QCOMPARE(parseLrc(QStringLiteral("[offset:1000]\n[00:00.50]A\n[00:01.50]B")), expected);
    }

    void textWithoutTimeStampsGivesNoLines()
    {
        QVERIFY(parseLrc(QStringLiteral("First\nSecond")).isEmpty());
    }

    void splitsPlainLyrics()
    {
        const QList<LyricLine> expected{{0, QStringLiteral("One")}, {0, QString()}, {0, QStringLiteral("Two")}};
        QCOMPARE(splitPlainLyrics(QStringLiteral("\n One \r\n\nTwo\n\n")), expected);
        QVERIFY(splitPlainLyrics(QStringLiteral("  \n ")).isEmpty());
    }

    void emptyInputGivesNoLines()
    {
        QVERIFY(parseLrc(QString()).isEmpty());
    }

    void parsesEnhancedLrcWordTimestampsAndFillsMissingEnds()
    {
        const QString text = QStringLiteral(
            "[00:10.00]<00:10.00>Hello <00:10.50>world <00:11.200>today<00:12.00>\n"
            "[00:15.00]Plain line without cues\n"
            "[00:18]<00:18>Last <00:19.1>line\n");
        const QList<LyricLine> lines = parseLrc(text);
        QCOMPARE(lines.size(), 3);

        QCOMPARE(lines.at(0).startMs, 10'000);
        QCOMPARE(lines.at(0).text, QStringLiteral("Hello world today"));
        QCOMPARE(lines.at(0).cues,
                 (QList<LyricCue>{
                     {10'000, 10'500, QStringLiteral("Hello ")},
                     {10'500, 11'200, QStringLiteral("world ")},
                     {11'200, 12'000, QStringLiteral("today")},
                 }));

        QCOMPARE(lines.at(1).startMs, 15'000);
        QCOMPARE(lines.at(1).text, QStringLiteral("Plain line without cues"));
        QVERIFY(lines.at(1).cues.isEmpty());

        QCOMPARE(lines.at(2).startMs, 18'000);
        QCOMPARE(lines.at(2).text, QStringLiteral("Last line"));
        QCOMPARE(lines.at(2).cues,
                 (QList<LyricCue>{
                     {18'000, 19'100, QStringLiteral("Last ")},
                     {19'100, 0, QStringLiteral("line")},
                 }));
    }

    void enhancedLrcFillsLastCueEndFromNextLineAndAppliesOffset()
    {
        const QString text = QStringLiteral(
            "[offset:+500]\n"
            "[00:00.40]<00:00.40>Word <00:00.80>two\n"
            "[00:02.00]Next\n");
        const QList<LyricLine> lines = parseLrc(text);
        QCOMPARE(lines.size(), 2);
        QCOMPARE(lines.at(0).startMs, 0);
        QCOMPARE(lines.at(0).text, QStringLiteral("Word two"));
        QCOMPARE(lines.at(0).cues,
                 (QList<LyricCue>{
                     {0, 300, QStringLiteral("Word ")},
                     {300, 1'500, QStringLiteral("two")},
                 }));
        QCOMPARE(lines.at(1).startMs, 1'500);
    }

    void enhancedLrcWithLeadingTextBeforeFirstInlineTag()
    {
        const QList<LyricLine> lines = parseLrc(QStringLiteral("[00:05.00]Start <00:05.40>later\n[00:06.00]End\n"));
        QCOMPARE(lines.size(), 2);
        QCOMPARE(lines.at(0).text, QStringLiteral("Start later"));
        QCOMPARE(lines.at(0).cues,
                 (QList<LyricCue>{
                     {5'000, 5'400, QStringLiteral("Start ")},
                     {5'400, 6'000, QStringLiteral("later")},
                 }));
    }
};

QTEST_APPLESS_MAIN(TestLrcParser)
#include "tst_lrcparser.moc"
