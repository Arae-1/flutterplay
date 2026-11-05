// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/logredaction.h"

#include <QTest>

using namespace Araeplay;

class TestLogRedaction : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void removesTheQueryOfAnAddress_data()
    {
        QTest::addColumn<QString>("text");
        QTest::addColumn<QString>("expected");

        QTest::newRow("plain") << QStringLiteral("Opening http://host:4533/rest/stream?u=ann&t=abc&s=def&id=1")
                               << QStringLiteral("Opening http://host:4533/rest/stream?<redacted>");
        QTest::newRow("quoted") << QStringLiteral("failed to open \"https://host/rest/stream?t=abc\" (error)")
                                << QStringLiteral("failed to open \"https://host/rest/stream?<redacted>\" (error)");
        QTest::newRow("two") << QStringLiteral("http://a/x?t=1 and HTTPS://b/y?s=2")
                             << QStringLiteral("http://a/x?<redacted> and HTTPS://b/y?<redacted>");
        QTest::newRow("no query") << QStringLiteral("http://host/rest/stream is down") << QStringLiteral("http://host/rest/stream is down");
        QTest::newRow("no address") << QStringLiteral("audio output failed: t=abc") << QStringLiteral("audio output failed: t=abc");
        QTest::newRow("file") << QStringLiteral("cannot open /tmp/a?b.wav") << QStringLiteral("cannot open /tmp/a?b.wav");
    }

    void removesTheQueryOfAnAddress()
    {
        QFETCH(QString, text);
        QFETCH(QString, expected);
        QCOMPARE(redactUrlQueries(text), expected);
    }
};

QTEST_APPLESS_MAIN(TestLogRedaction)
#include "tst_logredaction.moc"
