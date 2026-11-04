// SPDX-License-Identifier: GPL-3.0-or-later
#include "group/joinkey.h"

#include <QTest>

using namespace Araeplay;

class TestJoinKey : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void isValid_data()
    {
        QTest::addColumn<QString>("text");
        QTest::addColumn<bool>("valid");

        QTest::newRow("mixed") << "aZ09bY" << true;
        QTest::newRow("too short") << "aZ09b" << false;
        QTest::newRow("too long") << "aZ09bYc" << false;
        QTest::newRow("symbol") << "aZ09b-" << false;
        QTest::newRow("space") << "aZ09b " << false;
        QTest::newRow("non ascii") << QString::fromUtf8("aZ09bé") << false;
        QTest::newRow("empty") << "" << false;
    }

    void isValid()
    {
        QFETCH(QString, text);
        QFETCH(bool, valid);
        QCOMPARE(JoinKey::isValid(text), valid);
    }

    void generatedKeysAreValidAndDiffer()
    {
        const QString first = JoinKey::generate();
        const QString second = JoinKey::generate();
        QVERIFY(JoinKey::isValid(first));
        QVERIFY(JoinKey::isValid(second));
        QVERIFY(first != second);
    }
};

QTEST_APPLESS_MAIN(TestJoinKey)
#include "tst_joinkey.moc"
