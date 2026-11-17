// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/redaction.h"

#include <QTest>
#include <QUrlQuery>

using namespace Araeplay;

class TestRedaction : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void textKeepsTheKeysAndHidesTheValues_data()
    {
        QTest::addColumn<QString>("text");
        QTest::addColumn<QString>("expected");

        QTest::newRow("request") << QStringLiteral("Error transferring http://host:4533/rest/ping?u=ann&t=abc123&s=def456&v=1.16.1&c=araeplay&f=json - server replied: Not Found")
                                 << QStringLiteral("Error transferring http://host:4533/rest/ping?u=***&t=***&s=***&v=***&c=***&f=json - server replied: Not Found");
        QTest::newRow("first key") << QStringLiteral("http://h/rest/x?t=abc&id=7") << QStringLiteral("http://h/rest/x?t=***&id=7");
        QTest::newRow("password") << QStringLiteral("http://h/rest/x?id=7&p=enc:70617373") << QStringLiteral("http://h/rest/x?id=7&p=***");
        QTest::newRow("api key") << QStringLiteral("GET https://h/rest/x?apiKey=k%2Fey%3D&id=7 failed") << QStringLiteral("GET https://h/rest/x?apiKey=***&id=7 failed");
        QTest::newRow("encoded value") << QStringLiteral("http://h/x?u=an%20n%26x&t=a%2Bb") << QStringLiteral("http://h/x?u=***&t=***");
        QTest::newRow("quoted") << QStringLiteral("cannot open \"http://h/x?t=abc&s=def\" now") << QStringLiteral("cannot open \"http://h/x?t=***&s=***\" now");
        QTest::newRow("fragment") << QStringLiteral("http://h/x?t=abc#top") << QStringLiteral("http://h/x?t=***#top");
        QTest::newRow("two addresses") << QStringLiteral("http://a/x?t=1 then http://b/y?s=2&t=3") << QStringLiteral("http://a/x?t=*** then http://b/y?s=***&t=***");
        QTest::newRow("user information") << QStringLiteral("http://ann:secret@h/x?id=1") << QStringLiteral("http://ann:***@h/x?id=1");
        QTest::newRow("no secret") << QStringLiteral("http://h/rest/x?id=7&size=64") << QStringLiteral("http://h/rest/x?id=7&size=64");
        QTest::newRow("longer key") << QStringLiteral("http://h/x?title=abc&sort=name") << QStringLiteral("http://h/x?title=abc&sort=name");
        QTest::newRow("no address") << QStringLiteral("The server cannot be reached.") << QStringLiteral("The server cannot be reached.");
    }

    void textKeepsTheKeysAndHidesTheValues()
    {
        QFETCH(QString, text);
        QFETCH(QString, expected);
        QCOMPARE(redactText(text), expected);
    }

    void urlHidesTheValuesAndKeepsTheOthers()
    {
        const QUrl url(QStringLiteral("http://ann:secret@host:4533/rest/stream?u=ann&t=a%2Bb&s=def&id=7&apiKey=key&c=araeplay&v=1.16.1&p=enc%3A70"));
        const QUrl result = redactUrl(url);
        const QString text = result.toString();
        QVERIFY2(!text.contains(QStringLiteral("secret")), qPrintable(text));
        QVERIFY2(!text.contains(QStringLiteral("def")), qPrintable(text));
        QVERIFY2(!text.contains(QStringLiteral("a%2Bb")), qPrintable(text));
        const QUrlQuery query(result);
        for (const QString &key : {QStringLiteral("u"), QStringLiteral("t"), QStringLiteral("s"), QStringLiteral("p"), QStringLiteral("apiKey"),
                                   QStringLiteral("c"), QStringLiteral("v")}) {
            QVERIFY(query.hasQueryItem(key));
            QCOMPARE(query.queryItemValue(key), QStringLiteral("***"));
        }
        QCOMPARE(query.queryItemValue(QStringLiteral("id")), QStringLiteral("7"));
        QCOMPARE(result.host(), QStringLiteral("host"));
        QCOMPARE(result.path(), QStringLiteral("/rest/stream"));
    }

    void urlWithoutQueryStaysTheSame()
    {
        const QUrl url(QStringLiteral("http://host/rest/stream"));
        QCOMPARE(redactUrl(url), url);
    }
};

QTEST_APPLESS_MAIN(TestRedaction)
#include "tst_redaction.moc"
