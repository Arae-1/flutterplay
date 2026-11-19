// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/artistinfostore.h"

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
ArtistInfo infoWith(const QString &biography, const QStringList &similarIds)
{
    ArtistInfo info;
    info.biography = biography;
    info.lastFmUrl = QStringLiteral("https://www.last.fm/music/Someone");
    info.musicBrainzId = QStringLiteral("00000000-0000-4000-8000-000000000001");
    for (const QString &id : similarIds) {
        Artist artist;
        artist.id = id;
        info.similarArtists.append(artist);
    }
    return info;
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

class TestArtistInfoStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void nothingIsStoredAtFirst()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        const StoredArtistInfo stored = ArtistInfoStore(library).load(QStringLiteral("ar1"));
        QVERIFY(!stored.isStored());
        QVERIFY(stored.isEmpty());
    }

    void aSavedAnswerComesBackAndEachArtistHasItsOwn()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        ArtistInfoStore store(library);
        QVERIFY(store.save(QStringLiteral("ar1"), infoWith(QStringLiteral("Bio one"), {QStringLiteral("ar7"), QStringLiteral("ar3")}), 100));
        QVERIFY(store.save(QStringLiteral("ar2"), infoWith(QStringLiteral("Bio two"), {}), 200));

        const StoredArtistInfo one = store.load(QStringLiteral("ar1"));
        QVERIFY(one.isStored());
        QVERIFY(!one.isEmpty());
        QCOMPARE(one.biography, QStringLiteral("Bio one"));
        QCOMPARE(one.lastFmUrl, QStringLiteral("https://www.last.fm/music/Someone"));
        QCOMPARE(one.musicBrainzId, QStringLiteral("00000000-0000-4000-8000-000000000001"));
        QCOMPARE(one.similarIds, (QStringList{QStringLiteral("ar7"), QStringLiteral("ar3")}));
        QCOMPARE(one.fetchedAtMs, 100);
        QCOMPARE(store.load(QStringLiteral("ar2")).biography, QStringLiteral("Bio two"));
        QVERIFY(store.load(QStringLiteral("ar2")).similarIds.isEmpty());
    }

    void aNewAnswerReplacesTheOldOne()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        ArtistInfoStore store(library);
        QVERIFY(store.save(QStringLiteral("ar1"), infoWith(QStringLiteral("Old"), {QStringLiteral("ar7")}), 1));
        QVERIFY(store.save(QStringLiteral("ar1"), infoWith(QStringLiteral("New"), {QStringLiteral("ar8")}), 2));
        const StoredArtistInfo stored = store.load(QStringLiteral("ar1"));
        QCOMPARE(stored.biography, QStringLiteral("New"));
        QCOMPARE(stored.similarIds, (QStringList{QStringLiteral("ar8")}));
        QCOMPARE(stored.fetchedAtMs, 2);
    }

    void anAnswerWithNoContentIsAStoredAnswer()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        ArtistInfoStore store(library);
        QVERIFY(store.save(QStringLiteral("ar1"), ArtistInfo(), 55));
        const StoredArtistInfo stored = store.load(QStringLiteral("ar1"));
        QVERIFY(stored.isStored());
        QVERIFY(stored.isEmpty());
        QCOMPARE(stored.fetchedAtMs, 55);
    }

    void theAnswerStaysAfterANewStart()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore library;
            QVERIFY(library.open(path));
            QVERIFY(ArtistInfoStore(library).save(QStringLiteral("ar1"), infoWith(QStringLiteral("Bio"), {QStringLiteral("ar2")}), 9));
        }
        LibraryStore library;
        QVERIFY(library.open(path));
        QCOMPARE(ArtistInfoStore(library).load(QStringLiteral("ar1")).biography, QStringLiteral("Bio"));
    }

    void aDatabaseOfTheOldVersionGetsTheTable()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        QVERIFY(makeDatabaseOfVersion(path, 10));
        LibraryStore library;
        QVERIFY2(library.open(path), qPrintable(library.lastError()));
        QVERIFY(ArtistInfoStore(library).save(QStringLiteral("ar1"), infoWith(QStringLiteral("Again"), {}), 10));
        QCOMPARE(ArtistInfoStore(library).load(QStringLiteral("ar1")).biography, QStringLiteral("Again"));
    }

    void aRowWithBrokenSimilarIdsGivesNothing()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        QSqlQuery query(library.connection());
        QVERIFY(query.exec(QStringLiteral("INSERT INTO artist_info VALUES('ar1', 'Bio', '', '', 'not json', 5)")));
        QVERIFY(!ArtistInfoStore(library).load(QStringLiteral("ar1")).isStored());
        QVERIFY(query.exec(QStringLiteral("DELETE FROM artist_info")));
        QVERIFY(query.exec(QStringLiteral("INSERT INTO artist_info VALUES('ar1', 'Bio', '', '', '[\"ar2\", 3]', 5)")));
        QVERIFY(!ArtistInfoStore(library).load(QStringLiteral("ar1")).isStored());
    }
};

QTEST_GUILESS_MAIN(TestArtistInfoStore)
#include "tst_artistinfostore.moc"
