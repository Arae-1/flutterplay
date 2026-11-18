// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/artistinitials.h"

#include <QTest>

using namespace Araeplay;

class TestArtistInitials : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initials_data()
    {
        QTest::addColumn<QString>("name");
        QTest::addColumn<QString>("initials");

        QTest::newRow("empty") << QString() << QString();
        QTest::newRow("spaces only") << QStringLiteral("   \t ") << QString();
        QTest::newRow("one word") << QStringLiteral("Portishead") << QStringLiteral("P");
        QTest::newRow("two words") << QStringLiteral("Pink Floyd") << QStringLiteral("PF");
        QTest::newRow("three words") << QStringLiteral("Red Hot Chili") << QStringLiteral("RH");
        QTest::newRow("lower case") << QStringLiteral("the who") << QStringLiteral("TW");
        QTest::newRow("extra spaces") << QStringLiteral("  Daft   Punk  ") << QStringLiteral("DP");
        QTest::newRow("no break space") << QStringLiteral("Daft Punk") << QStringLiteral("DP");
        QTest::newRow("accent") << QStringLiteral("Édith Piaf") << QStringLiteral("ÉP");
        QTest::newRow("accent lower case") << QStringLiteral("élan") << QStringLiteral("É");
        QTest::newRow("digit") << QStringLiteral("2 Unlimited") << QStringLiteral("2U");
        QTest::newRow("only symbols") << QStringLiteral("!!!") << QString();
        QTest::newRow("leading symbol") << QStringLiteral("(Sandy) Alex G") << QStringLiteral("SA");
        QTest::newRow("symbol word is skipped") << QStringLiteral("Simon & Garfunkel") << QStringLiteral("SG");
        QTest::newRow("slash stays in the word") << QStringLiteral("AC/DC") << QStringLiteral("A");
        QTest::newRow("non Latin") << QStringLiteral("Кино Группа") << QStringLiteral("КГ");
        QTest::newRow("CJK") << QStringLiteral("宇多田 ヒカル") << QStringLiteral("宇ヒ");
        // A letter outside the basic plane has two UTF-16 units. The result keeps it whole.
        QTest::newRow("outside the basic plane") << QStringLiteral("\U00010428 Deseret") << QStringLiteral("\U00010400D");
    }

    void initials()
    {
        QFETCH(QString, name);
        QFETCH(QString, initials);
        QCOMPARE(artistInitials(name), initials);
    }
};

QTEST_APPLESS_MAIN(TestArtistInitials)
#include "tst_artistinitials.moc"
