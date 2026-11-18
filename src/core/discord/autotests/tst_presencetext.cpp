// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/presencetext.h"

#include <QTest>

using namespace Araeplay;

namespace
{
TrackInfo sample()
{
    TrackInfo track;
    track.title = QStringLiteral("Midnight City");
    track.artist = QStringLiteral("M83");
    track.album = QStringLiteral("Hurry Up");
    track.genre = QStringLiteral("Electronic");
    track.year = 2011;
    track.trackNumber = 3;
    track.durationMs = 243'000;
    return track;
}

QString repeated(const QString &text, int count)
{
    QString result;
    for (int i = 0; i < count; ++i) {
        result += text;
    }
    return result;
}
} // namespace

class TestPresenceText : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void everyPlaceholderTakesItsValue()
    {
        const TrackInfo track = sample();
        QCOMPARE(expandTemplate(QStringLiteral("{title}"), track, 1.0), QStringLiteral("Midnight City"));
        QCOMPARE(expandTemplate(QStringLiteral("{artist}"), track, 1.0), QStringLiteral("M83"));
        QCOMPARE(expandTemplate(QStringLiteral("{album}"), track, 1.0), QStringLiteral("Hurry Up"));
        QCOMPARE(expandTemplate(QStringLiteral("{year}"), track, 1.0), QStringLiteral("2011"));
        QCOMPARE(expandTemplate(QStringLiteral("{track}"), track, 1.0), QStringLiteral("3"));
        QCOMPARE(expandTemplate(QStringLiteral("{duration}"), track, 1.0), QStringLiteral("4:03"));
        QCOMPARE(expandTemplate(QStringLiteral("{genre}"), track, 1.0), QStringLiteral("Electronic"));
        QCOMPARE(expandTemplate(QStringLiteral("{speed}"), track, 1.5), QStringLiteral("1.5x"));
    }

    void placeholderListMatchesTheFunction()
    {
        // Each name in the list expands to something (the sample has a value for each).
        for (const QString &name : placeholderNames()) {
            QVERIFY2(!expandTemplate(QLatin1Char('{') + name + QLatin1Char('}'), sample(), 1.0).contains(QLatin1Char('{')), qPrintable(name));
        }
        QCOMPARE(placeholderNames().size(), 8);
    }

    void severalPlaceholdersAndPlainText()
    {
        QCOMPARE(expandTemplate(QStringLiteral("{artist} - {album} ({year}) #{track}"), sample(), 1.0), QStringLiteral("M83 - Hurry Up (2011) #3"));
    }

    void unknownPlaceholdersStayAsText()
    {
        QCOMPARE(expandTemplate(QStringLiteral("{nope} {title}"), sample(), 1.0), QStringLiteral("{nope} Midnight City"));
        QCOMPARE(expandTemplate(QStringLiteral("{Title}"), sample(), 1.0), QStringLiteral("{Title}")); // The names are case sensitive.
        QCOMPARE(expandTemplate(QStringLiteral("{}"), sample(), 1.0), QStringLiteral("{}"));
        QCOMPARE(expandTemplate(QStringLiteral("{title"), sample(), 1.0), QStringLiteral("{title"));
        QCOMPARE(expandTemplate(QStringLiteral("title}"), sample(), 1.0), QStringLiteral("title}"));
        QCOMPARE(expandTemplate(QStringLiteral("{{title}}"), sample(), 1.0), QStringLiteral("{Midnight City}"));
    }

    void valuesThatAreNotKnownGiveNothing()
    {
        TrackInfo track = sample();
        track.year = 0;
        track.trackNumber = 0;
        track.durationMs = 0;
        track.genre.clear();
        QCOMPARE(expandTemplate(QStringLiteral("[{year}{track}{duration}{genre}]"), track, 1.0), QStringLiteral("[]"));
    }

    void durationFormat()
    {
        TrackInfo track;
        track.durationMs = 59'999;
        QCOMPARE(expandTemplate(QStringLiteral("{duration}"), track, 1.0), QStringLiteral("0:59"));
        track.durationMs = 3'600'000;
        QCOMPARE(expandTemplate(QStringLiteral("{duration}"), track, 1.0), QStringLiteral("1:00:00"));
        track.durationMs = 3'725'000;
        QCOMPARE(expandTemplate(QStringLiteral("{duration}"), track, 1.0), QStringLiteral("1:02:05"));
    }

    void speedFormat()
    {
        QCOMPARE(expandTemplate(QStringLiteral("{speed}"), TrackInfo(), 1.0), QStringLiteral("1x"));
        QCOMPARE(expandTemplate(QStringLiteral("{speed}"), TrackInfo(), 0.25), QStringLiteral("0.25x"));
        QCOMPARE(expandTemplate(QStringLiteral("{speed}"), TrackInfo(), 4.0), QStringLiteral("4x"));
        QCOMPARE(expandTemplate(QStringLiteral("{speed}"), TrackInfo(), 1.05), QStringLiteral("1.05x"));
    }

    void emptyResultIsNotSent()
    {
        TrackInfo track;
        QVERIFY(renderField(QStringLiteral("{title}"), track, 1.0).isNull());
        QVERIFY(renderField(QString(), sample(), 1.0).isNull());
        QVERIFY(renderField(QStringLiteral("   {album}  "), track, 1.0).isNull());
    }

    void textIsTrimmed()
    {
        QCOMPARE(renderField(QStringLiteral("  {title}  "), sample(), 1.0), QStringLiteral("Midnight City"));
    }

    void controlCharactersBecomeSpaces()
    {
        QCOMPARE(fitFieldText(QStringLiteral("a\nb\tc")), QStringLiteral("a b c"));
        QVERIFY(fitFieldText(QStringLiteral("\n\r\t")).isNull());
    }

    void oneCharacterGetsPadded()
    {
        const QString padded = fitFieldText(QStringLiteral("A"));
        QCOMPARE(padded.size(), 2);
        QVERIFY(padded.startsWith(QLatin1Char('A')));
        QCOMPARE(fitFieldText(QStringLiteral("AB")), QStringLiteral("AB"));
    }

    void limitIs128AndLongTextIsCut()
    {
        const QString exact = repeated(QStringLiteral("a"), kMaxFieldLength);
        QCOMPARE(fitFieldText(exact), exact);
        const QString cut = fitFieldText(repeated(QStringLiteral("a"), kMaxFieldLength + 1));
        QCOMPARE(cut.size(), kMaxFieldLength);
        QVERIFY(cut.endsWith(QChar(0x2026)));
        QCOMPARE(cut.left(kMaxFieldLength - 1), repeated(QStringLiteral("a"), kMaxFieldLength - 1));
    }

    void countsUtf16UnitsAndKeepsSurrogatePairsWhole()
    {
        // U+1F3B5 needs two UTF-16 units. 64 of them are exactly 128 units: no cut.
        const QString note = QString::fromUcs4(U"\U0001F3B5");
        QCOMPARE(note.size(), 2);
        const QString full = repeated(note, 64);
        QCOMPARE(fitFieldText(full), full);
        // 65 of them: the cut must not split a pair, and the result must fit.
        const QString cut = fitFieldText(repeated(note, 65));
        QVERIFY(cut.size() <= kMaxFieldLength);
        QVERIFY(cut.endsWith(QChar(0x2026)));
        QVERIFY(!cut.at(cut.size() - 2).isHighSurrogate());
        QCOMPARE(cut.left(cut.size() - 1), repeated(note, 63));
    }

    void cuttingAtAnOddPositionDropsTheHalfPair()
    {
        // 126 plain units, then a pair (units 126 and 127), then more text. The cut point (unit 127) is inside the pair.
        const QString note = QString::fromUcs4(U"\U0001F3B5");
        const QString text = repeated(QStringLiteral("a"), 126) + note + QStringLiteral("bb");
        QCOMPARE(fitFieldText(text), repeated(QStringLiteral("a"), 126) + QChar(0x2026));
    }

    void multiByteTextCountsCharactersNotBytes()
    {
        const QString german = repeated(QStringLiteral("ä"), 100); // 200 bytes in UTF-8, 100 units.
        QCOMPARE(fitFieldText(german), german);
    }

    void longTitleInATemplateIsCut()
    {
        TrackInfo track = sample();
        track.title = repeated(QStringLiteral("x"), 300);
        const QString result = renderField(QStringLiteral("{title} - {artist}"), track, 1.0);
        QCOMPARE(result.size(), kMaxFieldLength);
    }
};

QTEST_APPLESS_MAIN(TestPresenceText)
#include "tst_presencetext.moc"
