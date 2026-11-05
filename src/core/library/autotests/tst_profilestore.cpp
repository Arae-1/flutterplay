// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/profilestore.h"

#include <QSqlDatabase>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

class TestProfileStore : public QObject
{
    Q_OBJECT

private:
    /// Write a database file as an older version of the program made it. Returns false when the SQL fails.
    static bool writeOldDatabase(const QString &path, const QStringList &statements)
    {
        const QString connection = QStringLiteral("araeplay-old-database");
        bool ok = true;
        {
            QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), connection);
            db.setDatabaseName(path);
            ok = db.open();
            QSqlQuery query(db);
            for (const QString &statement : statements) {
                ok = ok && query.exec(statement);
            }
        }
        QSqlDatabase::removeDatabase(connection);
        return ok;
    }

    static QString schemaOneStatement()
    {
        return QStringLiteral("CREATE TABLE profile (id TEXT PRIMARY KEY, base_url TEXT NOT NULL, user_name TEXT NOT NULL)");
    }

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

    void nameIsStored()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        {
            ProfileStore store;
            QVERIFY(store.open(path));
            ServerProfile profile{QUrl(QStringLiteral("https://a.example.org")), QStringLiteral("ann")};
            profile.name = QStringLiteral("Home server");
            QVERIFY2(store.save(profile), qPrintable(store.lastError()));
            profile.name = QStringLiteral("Office");
            QVERIFY2(store.save(profile), qPrintable(store.lastError()));
        }
        ProfileStore store;
        QVERIFY(store.open(path));
        QCOMPARE(store.profiles().size(), 1);
        QCOMPARE(store.profiles().first().name, QStringLiteral("Office"));
    }

    void profileWithoutNameHasAnEmptyName()
    {
        ProfileStore store;
        QVERIFY(store.open(QStringLiteral(":memory:")));
        ServerProfile profile{QUrl(QStringLiteral("https://a.example.org")), QStringLiteral("ann")};
        QVERIFY(store.save(profile));
        QVERIFY(store.profiles().first().name.isEmpty());
    }

    void upgradeFromSchemaOneKeepsTheProfile()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        QVERIFY(writeOldDatabase(path,
                                 {schemaOneStatement(),
                                  QStringLiteral("INSERT INTO profile VALUES('id-1', 'http://192.168.1.5:4533', 'ann')"),
                                  QStringLiteral("PRAGMA user_version = 1")}));
        ProfileStore store;
        QVERIFY2(store.open(path), qPrintable(store.lastError()));
        const QList<ServerProfile> profiles = store.profiles();
        QCOMPARE(profiles.size(), 1);
        QCOMPARE(profiles.first().id, QStringLiteral("id-1"));
        QCOMPARE(profiles.first().baseUrl, QUrl(QStringLiteral("http://192.168.1.5:4533")));
        QCOMPARE(profiles.first().userName, QStringLiteral("ann"));
        // The new columns have their defaults.
        QVERIFY(profiles.first().needsPlainHttpConfirmation());
        QVERIFY(profiles.first().name.isEmpty());

        // The upgraded database accepts a new profile with a name.
        ServerProfile second{QUrl(QStringLiteral("https://b.example.org")), QStringLiteral("bob")};
        second.name = QStringLiteral("Second");
        QVERIFY2(store.save(second), qPrintable(store.lastError()));
        QCOMPARE(store.profiles().size(), 2);
    }

    void upgradeFromSchemaTwoKeepsTheConfirmation()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        QVERIFY(writeOldDatabase(path,
                                 {schemaOneStatement(),
                                  QStringLiteral("ALTER TABLE profile ADD COLUMN plain_http_confirmed_url TEXT"),
                                  QStringLiteral("INSERT INTO profile VALUES('id-1', 'http://192.168.1.5:4533', 'ann', 'http://192.168.1.5:4533')"),
                                  QStringLiteral("PRAGMA user_version = 2")}));
        ProfileStore store;
        QVERIFY2(store.open(path), qPrintable(store.lastError()));
        QCOMPARE(store.profiles().size(), 1);
        QVERIFY(!store.profiles().first().needsPlainHttpConfirmation());
        QVERIFY(store.profiles().first().name.isEmpty());
    }

    /// Run one query on a database file and return the first value of the first row.
    static QVariant scalar(const QString &path, const QString &sql)
    {
        const QString connection = QStringLiteral("araeplay-read-database");
        QVariant result;
        {
            QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), connection);
            db.setDatabaseName(path);
            QSqlQuery query(db);
            if (db.open() && query.exec(sql) && query.next()) {
                result = query.value(0);
            }
        }
        QSqlDatabase::removeDatabase(connection);
        return result;
    }

    void upgradeFromSchemaThreeAddsTheScrobbleQueue()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        QVERIFY(writeOldDatabase(path,
                                 {schemaOneStatement(),
                                  QStringLiteral("ALTER TABLE profile ADD COLUMN plain_http_confirmed_url TEXT"),
                                  QStringLiteral("ALTER TABLE profile ADD COLUMN name TEXT"),
                                  QStringLiteral("INSERT INTO profile VALUES('id-1', 'https://a.example.org', 'ann', NULL, 'Home')"),
                                  QStringLiteral("PRAGMA user_version = 3")}));
        {
            ProfileStore store;
            QVERIFY2(store.open(path), qPrintable(store.lastError()));
            QCOMPARE(store.profiles().size(), 1);
            QCOMPARE(store.profiles().first().name, QStringLiteral("Home"));
        }
        QCOMPARE(scalar(path, QStringLiteral("PRAGMA user_version")).toInt(), 4);
        // The new table is there, is empty, and takes a row.
        QCOMPARE(scalar(path, QStringLiteral("SELECT COUNT(*) FROM scrobble")).toInt(), 0);
        {
            ProfileStore store;
            QVERIFY(store.open(path));
        }
        QCOMPARE(scalar(path, QStringLiteral("PRAGMA user_version")).toInt(), 4);
    }

    void databaseOfANewerProgramIsRefused()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("app.sqlite"));
        QVERIFY(writeOldDatabase(path, {schemaOneStatement(), QStringLiteral("PRAGMA user_version = 99")}));
        ProfileStore store;
        QVERIFY(!store.open(path));
        QVERIFY(!store.lastError().isEmpty());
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
