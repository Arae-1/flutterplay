// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/homeliststore.h"

#include "core/library/sqlmigrations.h"

#include <QDir>
#include <QFile>
#include <QSqlDatabase>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

namespace
{
Album albumWithId(const QString &id)
{
    Album album;
    album.id = id;
    album.name = QStringLiteral("Name ") + id;
    album.artistId = QStringLiteral("ar-") + id;
    album.artistName = QStringLiteral("Artist ") + id;
    album.year = 1999;
    album.genre = QStringLiteral("Rock");
    album.songCount = 11;
    album.durationMs = 2'400'000;
    album.coverArtId = QStringLiteral("al-") + id;
    return album;
}

QStringList idsOf(const QList<Album> &albums)
{
    QStringList ids;
    for (const Album &album : albums) {
        ids.append(album.id);
    }
    return ids;
}
/// Make a library cache file of an older schema version: the first "version" migrations of the application, and nothing more.
/// The next LibraryStore::open() then applies the later migrations.
bool makeDatabaseOfVersion(const QString &path, int version)
{
    QTemporaryDir migrations;
    const QString source = QStringLiteral(":/araeplay/library/migrations");
    const QStringList files = QDir(source).entryList({QStringLiteral("*.sql")}, QDir::Files, QDir::Name);
    for (int i = 0; i < version && i < files.size(); ++i) {
        if (!QFile::copy(source + QLatin1Char('/') + files.at(i), migrations.filePath(files.at(i)))) {
            return false;
        }
    }
    const QString connection = QStringLiteral("old-version-") + QString::number(version);
    bool ok = false;
    {
        QSqlDatabase database = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), connection);
        database.setDatabaseName(path);
        QString error;
        ok = database.open() && applyMigrations(database, migrations.path(), &error);
        database.close();
    }
    QSqlDatabase::removeDatabase(connection);
    return ok;
}
} // namespace

class TestHomeListStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void nothingIsStoredAtFirst()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        const HomeList list = HomeListStore(library).load(QStringLiteral("recent"));
        QVERIFY(!list.isStored());
        QVERIFY(list.albums.isEmpty());
    }

    void aSavedListComesBackInOrderWithItsFields()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        HomeListStore store(library);
        Album first = albumWithId(QStringLiteral("b"));
        first.starredAt = QStringLiteral("2026-11-01T00:00:00Z");
        first.rating = 4;
        QVERIFY(store.save(QStringLiteral("recent"), {first, albumWithId(QStringLiteral("a")), albumWithId(QStringLiteral("c"))}, 1000));

        const HomeList list = store.load(QStringLiteral("recent"));
        QVERIFY(list.isStored());
        QCOMPARE(list.fetchedAtMs, 1000);
        QCOMPARE(idsOf(list.albums), (QStringList{QStringLiteral("b"), QStringLiteral("a"), QStringLiteral("c")}));
        const Album &loaded = list.albums.first();
        QCOMPARE(loaded.name, QStringLiteral("Name b"));
        QCOMPARE(loaded.artistId, QStringLiteral("ar-b"));
        QCOMPARE(loaded.artistName, QStringLiteral("Artist b"));
        QCOMPARE(loaded.year, 1999);
        QCOMPARE(loaded.genre, QStringLiteral("Rock"));
        QCOMPARE(loaded.songCount, 11);
        QCOMPARE(loaded.durationMs, 2'400'000);
        QCOMPARE(loaded.coverArtId, QStringLiteral("al-b"));
        QVERIFY(loaded.isStarred());
        QCOMPARE(loaded.rating, 4);
    }

    void aNewSaveReplacesTheListOfTheSameTypeOnly()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        HomeListStore store(library);
        QVERIFY(store.save(QStringLiteral("recent"), {albumWithId(QStringLiteral("a")), albumWithId(QStringLiteral("b"))}, 1));
        QVERIFY(store.save(QStringLiteral("newest"), {albumWithId(QStringLiteral("x"))}, 2));
        QVERIFY(store.save(QStringLiteral("recent"), {albumWithId(QStringLiteral("c"))}, 3));

        QCOMPARE(idsOf(store.load(QStringLiteral("recent")).albums), (QStringList{QStringLiteral("c")}));
        QCOMPARE(store.load(QStringLiteral("recent")).fetchedAtMs, 3);
        QCOMPARE(idsOf(store.load(QStringLiteral("newest")).albums), (QStringList{QStringLiteral("x")}));
    }

    void anEmptyListIsAStoredList()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        HomeListStore store(library);
        QVERIFY(store.save(QStringLiteral("frequent"), {albumWithId(QStringLiteral("a"))}, 5));
        QVERIFY(store.save(QStringLiteral("frequent"), {}, 6));
        const HomeList list = store.load(QStringLiteral("frequent"));
        QVERIFY(list.isStored());
        QCOMPARE(list.fetchedAtMs, 6);
        QVERIFY(list.albums.isEmpty());
    }

    void theListsStayAfterANewStart()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore library;
            QVERIFY(library.open(path));
            QVERIFY(HomeListStore(library).save(QStringLiteral("random"), {albumWithId(QStringLiteral("a")), albumWithId(QStringLiteral("b"))}, 77));
        }
        LibraryStore library;
        QVERIFY(library.open(path));
        const HomeList list = HomeListStore(library).load(QStringLiteral("random"));
        QCOMPARE(idsOf(list.albums), (QStringList{QStringLiteral("a"), QStringLiteral("b")}));
        QCOMPARE(list.fetchedAtMs, 77);
    }

    void aDatabaseOfTheOldVersionGetsTheTables()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        QVERIFY(makeDatabaseOfVersion(path, 9));
        LibraryStore library;
        QVERIFY2(library.open(path), qPrintable(library.lastError()));
        QVERIFY(HomeListStore(library).save(QStringLiteral("recent"), {albumWithId(QStringLiteral("a"))}, 1));
        QCOMPARE(HomeListStore(library).load(QStringLiteral("recent")).albums.size(), 1);
    }
};

QTEST_GUILESS_MAIN(TestHomeListStore)
#include "tst_homeliststore.moc"
