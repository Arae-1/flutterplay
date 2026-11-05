// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/profilestore.h"
#include "core/scrobble/scrobblestore.h"

#include <QSqlDatabase>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

class TestScrobbleStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void startsEmpty()
    {
        ScrobbleStore store;
        QVERIFY2(store.open(QStringLiteral(":memory:")), qPrintable(store.lastError()));
        QVERIFY(store.pending(QStringLiteral("p"), 10).isEmpty());
        QCOMPARE(store.count(QStringLiteral("p")), 0);
    }

    void playsKeepTheirOrderAndAreSeparatedByProfile()
    {
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        QVERIFY(store.add(QStringLiteral("p1"), QStringLiteral("s-b"), 2000) > 0);
        QVERIFY(store.add(QStringLiteral("p2"), QStringLiteral("s-x"), 2500) > 0);
        QVERIFY(store.add(QStringLiteral("p1"), QStringLiteral("s-a"), 1000) > 0); // An older play that was stored later.
        QVERIFY(store.add(QStringLiteral("p1"), QStringLiteral("s-b"), 3000) > 0);

        const QList<PendingScrobble> plays = store.pending(QStringLiteral("p1"), 10);
        QCOMPARE(plays.size(), 3);
        // The order is the order of the stores and not the time of the plays.
        QCOMPARE(plays.at(0).songId, QStringLiteral("s-b"));
        QCOMPARE(plays.at(0).playedAtMs, qint64(2000));
        QCOMPARE(plays.at(1).songId, QStringLiteral("s-a"));
        QCOMPARE(plays.at(2).playedAtMs, qint64(3000));
        QCOMPARE(store.pending(QStringLiteral("p1"), 2).size(), 2);
        QCOMPARE(store.count(QStringLiteral("p2")), 1);
    }

    void removeTakesOnePlay()
    {
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        const qint64 first = store.add(QStringLiteral("p"), QStringLiteral("a"), 1);
        store.add(QStringLiteral("p"), QStringLiteral("b"), 2);
        QVERIFY(store.remove(first));
        const QList<PendingScrobble> plays = store.pending(QStringLiteral("p"), 10);
        QCOMPARE(plays.size(), 1);
        QCOMPARE(plays.first().songId, QStringLiteral("b"));
    }

    void aRowNumberIsNeverUsedAgain()
    {
        ScrobbleStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        const qint64 first = store.add(QStringLiteral("p"), QStringLiteral("a"), 1);
        QVERIFY(store.remove(first));
        QVERIFY(store.add(QStringLiteral("p"), QStringLiteral("b"), 2) > first);
    }

    void playsSurviveAReopenOfTheFile()
    {
        // The program can end at any moment. A stored play is on disk when add() returns, without a close.
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        {
            ScrobbleStore store;
            QVERIFY2(store.open(path), qPrintable(store.lastError()));
            QVERIFY(store.add(QStringLiteral("p"), QStringLiteral("a"), 1000) > 0);
            QVERIFY(store.add(QStringLiteral("p"), QStringLiteral("b"), 2000) > 0);

            // A second connection sees the rows while the first one is still open.
            ScrobbleStore other;
            QVERIFY(other.open(path));
            QCOMPARE(other.count(QStringLiteral("p")), 2);
        }
        ScrobbleStore store;
        QVERIFY(store.open(path));
        const QList<PendingScrobble> plays = store.pending(QStringLiteral("p"), 10);
        QCOMPARE(plays.size(), 2);
        QCOMPARE(plays.at(0).songId, QStringLiteral("a"));
        QCOMPARE(plays.at(1).playedAtMs, qint64(2000));
    }

    void theStoreAndTheProfileStoreShareOneFile()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        ProfileStore profiles;
        QVERIFY(profiles.open(path));
        ServerProfile profile{QUrl(QStringLiteral("https://a.example.org")), QStringLiteral("ann")};
        QVERIFY(profiles.save(profile));
        ScrobbleStore store;
        QVERIFY2(store.open(path), qPrintable(store.lastError()));
        QVERIFY(store.add(profile.id, QStringLiteral("a"), 1) > 0);
        // The profile store can write while the store is open.
        ServerProfile second{QUrl(QStringLiteral("https://b.example.org")), QStringLiteral("bob")};
        QVERIFY2(profiles.save(second), qPrintable(profiles.lastError()));
        QVERIFY(store.add(second.id, QStringLiteral("b"), 2) > 0);

        // Removing a profile removes its plays and no other plays.
        QVERIFY2(profiles.remove(profile.id), qPrintable(profiles.lastError()));
        QCOMPARE(store.count(profile.id), 0);
        QCOMPARE(store.count(second.id), 1);
    }

    void aDatabaseOfSchemaThreeGetsTheTableAndKeepsItsProfile()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        {
            // The file as the program of schema version 3 wrote it.
            const QString connection = QStringLiteral("araeplay-old-database");
            {
                QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), connection);
                db.setDatabaseName(path);
                QVERIFY(db.open());
                QSqlQuery query(db);
                for (const QString &statement : {QStringLiteral("CREATE TABLE profile (id TEXT PRIMARY KEY, base_url TEXT NOT NULL, user_name TEXT NOT NULL, "
                                                                "plain_http_confirmed_url TEXT, name TEXT)"),
                                                 QStringLiteral("INSERT INTO profile VALUES('id-1', 'https://a.example.org', 'ann', NULL, 'Home')"),
                                                 QStringLiteral("PRAGMA user_version = 3")}) {
                    QVERIFY(query.exec(statement));
                }
            }
            QSqlDatabase::removeDatabase(connection);
        }
        // The queue is the first to open the file.
        {
            ScrobbleStore store;
            QVERIFY2(store.open(path), qPrintable(store.lastError()));
            QVERIFY(store.add(QStringLiteral("id-1"), QStringLiteral("a"), 1) > 0);
        }
        ProfileStore profiles;
        QVERIFY2(profiles.open(path), qPrintable(profiles.lastError()));
        QCOMPARE(profiles.profiles().size(), 1);
        QCOMPARE(profiles.profiles().first().name, QStringLiteral("Home"));
        ScrobbleStore store;
        QVERIFY(store.open(path));
        QCOMPARE(store.count(QStringLiteral("id-1")), 1);
    }
};

QTEST_MAIN(TestScrobbleStore)
#include "tst_scrobblestore.moc"
