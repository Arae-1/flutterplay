// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/htmltext.h"

#include <QTest>

using namespace Araeplay;

class TestHtmlText : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void plainTextStaysAsItIs()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("A band from Oslo.")), QStringLiteral("A band from Oslo."));
        QCOMPARE(plainTextFromHtml(QString()), QString());
        QCOMPARE(plainTextFromHtml(QStringLiteral("One\nTwo")), QStringLiteral("One\nTwo"));
    }

    void tagsGoAndTheTextOfALinkStays()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("Hello <b>big</b> <i>world</i>.")), QStringLiteral("Hello big world."));
        QCOMPARE(plainTextFromHtml(QStringLiteral("Text <a href=\"https://www.last.fm/music/X\" rel=\"nofollow\">Read more on Last.fm</a>")),
                 QStringLiteral("Text Read more on Last.fm"));
        QVERIFY(!plainTextFromHtml(QStringLiteral("<a href=\"https://example.invalid/\">x</a>")).contains(QLatin1String("example.invalid")));
    }

    void breaksAndParagraphsGiveLines()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("One<br>Two<br/>Three<BR />Four")), QStringLiteral("One\nTwo\nThree\nFour"));
        // The end of a paragraph and the start of the next one give one empty line between them.
        QCOMPARE(plainTextFromHtml(QStringLiteral("<p>First</p><p>Second</p>")), QStringLiteral("First\n\nSecond"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("<ul><li>One</li><li>Two</li></ul>")), QStringLiteral("One\n\nTwo"));
        // Many empty lines are one empty line. The lines at the ends go away.
        QCOMPARE(plainTextFromHtml(QStringLiteral("\n\n One \n\n\n\n Two \n\n")), QStringLiteral("One\n\nTwo"));
    }

    void entitiesGiveTheirCharacters()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("Tom &amp; Jerry &lt;3 &quot;x&quot; &apos;y&apos; &gt;")), QStringLiteral("Tom & Jerry <3 \"x\" 'y' >"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("caf&#233; &#x1F3B5; a&nbsp;b")), QString::fromUtf8("café \xF0\x9F\x8E\xB5 a\xC2\xA0" "b"));
        // An entity is decoded one time: the result is text, not HTML.
        QCOMPARE(plainTextFromHtml(QStringLiteral("&amp;lt;b&amp;gt;")), QStringLiteral("&lt;b&gt;"));
    }

    void entitiesThatAreNotValidStayOrBecomeTheReplacementCharacter()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("R&B and AT&T")), QStringLiteral("R&B and AT&T"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("a &unknown; b")), QStringLiteral("a &unknown; b"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("a&#0;b")), QString::fromUtf8("a\xEF\xBF\xBD" "b"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("a&#xD800;b")), QString::fromUtf8("a\xEF\xBF\xBD" "b"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("a&#1114112;b")), QString::fromUtf8("a\xEF\xBF\xBD" "b"));
        // A name that is too long for an entity is text.
        QCOMPARE(plainTextFromHtml(QStringLiteral("a&#99999999999;b")), QStringLiteral("a&#99999999999;b"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("a & b; c")), QStringLiteral("a & b; c"));
    }

    void aSignThatIsNotATagStays()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("2 < 3 and 4 > 1")), QStringLiteral("2 < 3 and 4 > 1"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("a <b")), QStringLiteral("a <b"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("end <")), QStringLiteral("end <"));
    }

    void scriptAndStyleHaveNoText()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("A<script>alert('x')</script>B<style>p {color: red}</style>C")), QStringLiteral("ABC"));
        // An element that never ends takes the rest of the text.
        QCOMPARE(plainTextFromHtml(QStringLiteral("A<script>alert('x')")), QStringLiteral("A"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("A<SCRIPT>x</SCRIPT >B")), QStringLiteral("AB"));
    }

    void commentsAndOddTagsGoAway()
    {
        QCOMPARE(plainTextFromHtml(QStringLiteral("A<!-- hidden -->B")), QStringLiteral("AB"));
        QCOMPARE(plainTextFromHtml(QStringLiteral("A<?xml version=\"1.0\"?>B")), QStringLiteral("AB"));
        // A tag with a ">" inside a quoted attribute ends at the first ">". The rest is text, never a tag again.
        QVERIFY(!plainTextFromHtml(QStringLiteral("<img src=x onerror=alert(1)>text")).contains(QLatin1Char('<')));
    }

    void aLongInputWithManyTagsEnds()
    {
        QString html;
        for (int i = 0; i < 20000; ++i) {
            html += QStringLiteral("<b>a</b>&amp;<");
        }
        QVERIFY(plainTextFromHtml(html).startsWith(QLatin1String("a&<")));
    }
};

QTEST_GUILESS_MAIN(TestHtmlText)
#include "tst_htmltext.moc"
