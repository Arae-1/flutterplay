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

    void emptyInputGivesNoLines()
    {
        QVERIFY(parseLrc(QString()).isEmpty());
    }
};

QTEST_APPLESS_MAIN(TestLrcParser)
#include "tst_lrcparser.moc"
