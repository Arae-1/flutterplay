// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/api/serverprofile.h"

#include <QTest>

using namespace Araeplay;

class TestServerProfile : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void validity_data()
    {
        QTest::addColumn<QString>("url");
        QTest::addColumn<QString>("user");
        QTest::addColumn<bool>("valid");
        QTest::addColumn<bool>("plainHttp");

        QTest::newRow("https") << "https://music.example.org" << "ann" << true << false;
        QTest::newRow("http") << "http://192.168.1.5:4533" << "ann" << true << true;
        QTest::newRow("no user") << "https://music.example.org" << "" << false << false;
        QTest::newRow("no host") << "https://" << "ann" << false << false;
        QTest::newRow("other scheme") << "ftp://music.example.org" << "ann" << false << false;
    }

    void validity()
    {
        QFETCH(QString, url);
        QFETCH(QString, user);
        QFETCH(bool, valid);
        QFETCH(bool, plainHttp);

        const ServerProfile profile{QUrl(url), user};
        QCOMPARE(profile.isValid(), valid);
        QCOMPARE(profile.usesPlainHttp(), plainHttp);
    }

    void plainHttpNeedsConfirmationUntilConfirmed()
    {
        ServerProfile profile{QUrl(QStringLiteral("http://192.168.1.5:4533")), QStringLiteral("ann")};
        QVERIFY(profile.needsPlainHttpConfirmation());
        profile.confirmPlainHttp();
        QVERIFY(!profile.needsPlainHttpConfirmation());
    }

    void changedAddressResetsConfirmation()
    {
        ServerProfile profile{QUrl(QStringLiteral("http://192.168.1.5:4533")), QStringLiteral("ann")};
        profile.confirmPlainHttp();
        profile.baseUrl = QUrl(QStringLiteral("http://192.168.1.6:4533"));
        QVERIFY(profile.needsPlainHttpConfirmation());
        profile.baseUrl = QUrl(QStringLiteral("http://192.168.1.5:4533"));
        QVERIFY(!profile.needsPlainHttpConfirmation());
    }

    void encryptedAddressNeedsNoConfirmation()
    {
        const ServerProfile profile{QUrl(QStringLiteral("https://music.example.org")), QStringLiteral("ann")};
        QVERIFY(!profile.needsPlainHttpConfirmation());
    }

    void displayNameIsTheNameThenTheHostThenTheAddress()
    {
        ServerProfile profile{QUrl(QStringLiteral("https://music.example.org/navidrome")), QStringLiteral("ann")};
        QCOMPARE(profile.displayName(), QStringLiteral("music.example.org"));
        profile.name = QStringLiteral("Home");
        QCOMPARE(profile.displayName(), QStringLiteral("Home"));
        const ServerProfile noHost{QUrl(QStringLiteral("not an address")), QStringLiteral("ann")};
        QCOMPARE(noHost.displayName(), QStringLiteral("not an address"));
    }
};

QTEST_APPLESS_MAIN(TestServerProfile)
#include "tst_serverprofile.moc"
