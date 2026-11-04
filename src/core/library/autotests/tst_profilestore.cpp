// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/profilestore.h"

#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

class TestProfileStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void startsEmpty()
    {
        ProfileStore store;
        QVERIFY2(store.open(QStringLiteral(":memory:")), qPrintable(store.lastError()));
        QVERIFY(store.profiles().isEmpty());
    }

    void saveAssignsAnId()
    {
        ProfileStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        ServerProfile profile{QUrl(QStringLiteral("https://music.example.org/navidrome")), QStringLiteral("ann")};
        QVERIFY(profile.id.isEmpty());
        QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        QVERIFY(!profile.id.isEmpty());

        const QList<ServerProfile> profiles = store.profiles();
        QCOMPARE(profiles.size(), 1);
        QCOMPARE(profiles.first().id, profile.id);
        QCOMPARE(profiles.first().baseUrl, profile.baseUrl);
        QCOMPARE(profiles.first().userName, QStringLiteral("ann"));
    }

    void saveWithAnIdUpdates()
    {
        ProfileStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        ServerProfile profile{QUrl(QStringLiteral("http://192.168.1.5:4533")), QStringLiteral("ann")};
        QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        profile.userName = QStringLiteral("bob");
        QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        QCOMPARE(store.profiles().size(), 1);
        QCOMPARE(store.profiles().first().userName, QStringLiteral("bob"));
    }

    void removeDeletes()
    {
        ProfileStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        ServerProfile first{QUrl(QStringLiteral("https://a.example.org")), QStringLiteral("ann")};
        ServerProfile second{QUrl(QStringLiteral("https://b.example.org")), QStringLiteral("bob")};
        QVERIFY(store.save(first));
        QVERIFY(store.save(second));
        QVERIFY(store.remove(first.id));
        QCOMPARE(store.profiles().size(), 1);
        QCOMPARE(store.profiles().first().id, second.id);
    }

    void profilesSurviveReopen()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        QString id;
        {
            ProfileStore store;
            QVERIFY(store.open(path));
            ServerProfile profile{QUrl(QStringLiteral("https://a.example.org")), QStringLiteral("ann")};
            QVERIFY2(store.save(profile), qPrintable(store.lastError()));
            id = profile.id;
        }
        ProfileStore store;
        QVERIFY(store.open(path));
        QCOMPARE(store.profiles().size(), 1);
        QCOMPARE(store.profiles().first().id, id);
    }

    void plainHttpConfirmationIsStored()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        {
            ProfileStore store;
            QVERIFY(store.open(path));
            ServerProfile profile{QUrl(QStringLiteral("http://192.168.1.5:4533")), QStringLiteral("ann")};
            QVERIFY2(store.save(profile), qPrintable(store.lastError()));
            QVERIFY(store.profiles().first().needsPlainHttpConfirmation());
            profile.confirmPlainHttp();
            QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        }
        ProfileStore store;
        QVERIFY(store.open(path));
        QVERIFY(!store.profiles().first().needsPlainHttpConfirmation());
    }

    void changedAddressResetsStoredConfirmation()
    {
        ProfileStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        ServerProfile profile{QUrl(QStringLiteral("http://192.168.1.5:4533")), QStringLiteral("ann")};
        profile.confirmPlainHttp();
        QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        profile.baseUrl = QUrl(QStringLiteral("http://192.168.1.6:4533"));
        QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        QVERIFY(store.profiles().first().needsPlainHttpConfirmation());
    }

    void databaseTableHasNoPasswordColumn()
    {
        // The credential store keeps the password. The profile table must not have a place for it.
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        ProfileStore store;
        QVERIFY(store.open(path));
        ServerProfile profile{QUrl(QStringLiteral("https://a.example.org")), QStringLiteral("ann")};
        QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        store.close();

        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        const QByteArray content = file.readAll();
        QVERIFY(!content.contains("password"));
    }
};

QTEST_MAIN(TestProfileStore)
#include "tst_profilestore.moc"
