// SPDX-License-Identifier: GPL-3.0-or-later
// The test of the Rust object GroupText (crate flutterplay_desktop, module group_text). The C++ class had no test of its own, so the cases
// check each mapping of a number to its text, and the contract of the object (the file of the type). The numbers are the values of
// GroupGuestTransport::Error, GroupMode, and CommandResult.
#include "flutterplay_desktop/src/group_text.cxxqt.h"

#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTest>

using namespace Flutterplay;

class TestGroupTextRs : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
    }

    void error_data()
    {
        QTest::addColumn<int>("reason");
        QTest::addColumn<QString>("text");
        QTest::newRow("none") << 0 << QString();
        QTest::newRow("wrongKey") << 1 << QStringLiteral("The join key is not correct.");
        QTest::newRow("connectionLost") << 5 << QStringLiteral("The connection to the group was lost.");
        QTest::newRow("hostUnreachable") << 11
                                         << QStringLiteral("The host could not be reached. Check the address, the port, and the firewall of the host.");
        QTest::newRow("unknown") << 99 << QString();
    }
    void error()
    {
        QFETCH(int, reason);
        QFETCH(QString, text);
        Rust::GroupText group;
        QCOMPARE(group.error(reason), text);
    }

    void mode_data()
    {
        QTest::addColumn<int>("mode");
        QTest::addColumn<QString>("text");
        QTest::newRow("equal") << 1 << QStringLiteral("Everyone controls");
        QTest::newRow("hostControl") << 2 << QStringLiteral("Host controls, others suggest");
        QTest::newRow("unknown") << 0 << QString();
    }
    void mode()
    {
        QFETCH(int, mode);
        QFETCH(QString, text);
        Rust::GroupText group;
        QCOMPARE(group.mode(mode), text);
    }

    void refusal_data()
    {
        QTest::addColumn<int>("result");
        QTest::addColumn<QString>("winner");
        QTest::addColumn<QString>("text");
        QTest::newRow("ok") << 0 << QString() << QString();
        QTest::newRow("notAllowed") << 1 << QString() << QStringLiteral("Only the host controls this group.");
        QTest::newRow("staleNoName") << 10 << QString() << QStringLiteral("Another member changed the playback first.");
        QTest::newRow("stale") << 10 << QStringLiteral("Sam") << QStringLiteral("Sam changed the playback first.");
        QTest::newRow("playWins") << 11 << QStringLiteral("Sam") << QStringLiteral("Sam pressed play at the same time.");
        QTest::newRow("seekTakenNoName") << 12 << QString() << QStringLiteral("Another member seeked at the same time.");
    }
    void refusal()
    {
        QFETCH(int, result);
        QFETCH(QString, winner);
        QFETCH(QString, text);
        Rust::GroupText group;
        QCOMPARE(group.refusal(result, winner), text);
    }

    void reconnecting()
    {
        Rust::GroupText group;
        QCOMPARE(group.reconnecting(), QStringLiteral("Reconnecting…"));
    }

    /// The Rust object has the contract of the C++ class (the file of the type). The registration is in qmltypes.h and tst_qmlcontract.
    void theContractOfGroupTextStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/GroupText.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "GroupText.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::GroupText::staticMetaObject)).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestGroupTextRs)
#include "tst_grouptext.moc"
