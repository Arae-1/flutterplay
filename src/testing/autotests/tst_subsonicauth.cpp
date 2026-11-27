// SPDX-License-Identifier: GPL-3.0-or-later
#include "testing/subsonicauth.h"

#include <QRegularExpression>
#include <QSet>
#include <QTest>

using namespace Flutterplay;

class TestSubsonicAuth : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void tokenMatchesTheSpecificationExample()
    {
        // The example of the Subsonic API documentation: password "sesame" and salt "c19b2d".
        QCOMPARE(SubsonicAuth::makeToken(QStringLiteral("sesame"), QStringLiteral("c19b2d")), QStringLiteral("26719a1196d2a940705a59634eb18eab"));
    }

    void tokenUsesUtf8()
    {
        const QString token = SubsonicAuth::makeToken(QStringLiteral("pässwörd"), QStringLiteral("abc"));
        QCOMPARE(token.size(), 32);
        QVERIFY(token != SubsonicAuth::makeToken(QStringLiteral("passwoerd"), QStringLiteral("abc")));
    }

    void saltIsRandomHexadecimal()
    {
        QSet<QString> salts;
        const QRegularExpression pattern(QStringLiteral("^[0-9a-f]{16}$"));
        for (int i = 0; i < 50; ++i) {
            const QString salt = SubsonicAuth::makeSalt();
            QVERIFY2(pattern.match(salt).hasMatch(), qPrintable(salt));
            salts.insert(salt);
        }
        QCOMPARE(salts.size(), 50);
    }
};

QTEST_APPLESS_MAIN(TestSubsonicAuth)
#include "tst_subsonicauth.moc"
