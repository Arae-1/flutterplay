// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/playhistorystore.h"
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
Song makeSong(const QString &id, const QString &title, const QString &artist = QStringLiteral("Artist"), const QString &album = QStringLiteral("Album"), int year = 2000,
              qint64 durationMs = 200'000)
{
    Song song;
    song.id = id;
    song.title = title;
    song.artistId = QStringLiteral("ar-") + artist;
    song.artistName = artist;
    song.albumId = QStringLiteral("al-") + album;
    song.albumName = album;
    song.year = year;
    song.durationMs = durationMs;
    song.coverArtId = QStringLiteral("cover-") + id;
    return song;
}

QStringList idsOf(const QList<PlayHistoryEntry> &entries)
{
    QStringList ids;
    for (const PlayHistoryEntry &entry : entries) {
        ids.append(entry.song.id);
    }
    return ids;
}

QStringList list(std::initializer_list<const char *> items)
{
    QStringList result;
    for (const char *item : items) {
        result.append(QLatin1String(item));
    }
    return result;
}

/// Make a library cache file of an older schema version: the first "version" migrations of the application, and nothing more.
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
    const QString connection = QStringLiteral("old-version-history");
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

class TestPlayHistoryStore : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void nothingIsStoredAtFirst()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        QCOMPARE(store.count(), 0);
        QVERIFY(store.entries(SortSpec{}).isEmpty());
    }

    void aPlayKeepsTheFieldsThatTheListShows()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        QVERIFY(store.add(makeSong(QStringLiteral("s1"), QStringLiteral("Title"), QStringLiteral("An Artist"), QStringLiteral("An Album"), 1999, 123'000), 1'700'000'000'123));
        const QList<PlayHistoryEntry> entries = store.entries(SortSpec{});
        QCOMPARE(entries.size(), 1);
        const PlayHistoryEntry &entry = entries.first();
        QCOMPARE(entry.playedAtMs, 1'700'000'000'123);
        QVERIFY(entry.id > 0);
        QCOMPARE(entry.song.id, QStringLiteral("s1"));
        QCOMPARE(entry.song.title, QStringLiteral("Title"));
        QCOMPARE(entry.song.artistId, QStringLiteral("ar-An Artist"));
        QCOMPARE(entry.song.artistName, QStringLiteral("An Artist"));
        QCOMPARE(entry.song.albumId, QStringLiteral("al-An Album"));
        QCOMPARE(entry.song.albumName, QStringLiteral("An Album"));
        QCOMPARE(entry.song.year, 1999);
        QCOMPARE(entry.song.durationMs, 123'000);
        QCOMPARE(entry.song.coverArtId, QStringLiteral("cover-s1"));
    }

    void aSongWithNoNamesIsStoredToo()
    {
        // A song of a group may lack the ids. The columns do not allow NULL, and a null text must not reach them.
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        Song song;
        song.id = QStringLiteral("s1");
        QVERIFY(store.add(song, 5));
        QCOMPARE(store.entries(SortSpec{}).first().song.title, QString(QLatin1String("")));
    }

    void theSameSongTwiceIsTwoPlays()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        QVERIFY(store.add(makeSong(QStringLiteral("s1"), QStringLiteral("One")), 100));
        QVERIFY(store.add(makeSong(QStringLiteral("s1"), QStringLiteral("One")), 200));
        QCOMPARE(store.count(), 2);
        QCOMPARE(idsOf(store.entries(SortSpec{})), list({"s1", "s1"}));
    }

    void theDefaultOrderIsTheNewestPlayFirst()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        QVERIFY(store.add(makeSong(QStringLiteral("a"), QStringLiteral("A")), 100));
        QVERIFY(store.add(makeSong(QStringLiteral("b"), QStringLiteral("B")), 300));
        QVERIFY(store.add(makeSong(QStringLiteral("c"), QStringLiteral("C")), 200));
        // The default order, the field "time" without a direction word, and an unknown field give the newest first only when the order is descending.
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Time, true})), list({"b", "c", "a"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Time, false})), list({"a", "c", "b"}));
        QCOMPARE(idsOf(store.entries(SortSpec{QStringLiteral("nothing"), true})), list({"b", "c", "a"}));
    }

    void playsWithTheSameTimeComeInTheOrderOfTheNumber()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        QVERIFY(store.add(makeSong(QStringLiteral("a"), QStringLiteral("A")), 100));
        QVERIFY(store.add(makeSong(QStringLiteral("b"), QStringLiteral("B")), 100));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Time, true})), list({"b", "a"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Time, false})), list({"a", "b"}));
    }

    void everyFieldSortsWithTheSortKeysAndTheNewestPlayFirstOnATie()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        // Accents and case do not matter in the names. A year of 0 comes last in both directions.
        QVERIFY(store.add(makeSong(QStringLiteral("s1"), QStringLiteral("Émile"), QStringLiteral("Zed"), QStringLiteral("Beta"), 2001, 300'000), 10));
        QVERIFY(store.add(makeSong(QStringLiteral("s2"), QStringLiteral("alpha"), QStringLiteral("abe"), QStringLiteral("Gamma"), 0, 100'000), 20));
        QVERIFY(store.add(makeSong(QStringLiteral("s3"), QStringLiteral("Zulu"), QStringLiteral("Abe"), QStringLiteral("alpha"), 1990, 200'000), 30));
        QVERIFY(store.add(makeSong(QStringLiteral("s4"), QStringLiteral("alpha"), QStringLiteral("Zed"), QStringLiteral("Beta"), 2001, 100'000), 40));

        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Title, false})), list({"s4", "s2", "s1", "s3"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Title, true})), list({"s3", "s1", "s4", "s2"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Artist, false})), list({"s3", "s2", "s4", "s1"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Album, false})), list({"s3", "s4", "s1", "s2"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Year, false})), list({"s3", "s4", "s1", "s2"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Year, true})), list({"s4", "s1", "s3", "s2"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Duration, false})), list({"s4", "s2", "s3", "s1"}));
        QCOMPARE(idsOf(store.entries(SortSpec{SortField::Duration, true})), list({"s1", "s3", "s4", "s2"}));
    }

    void theTableKeepsTheNewestPlaysOnly()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        for (int i = 0; i < PlayHistoryStore::kMaxEntries; ++i) {
            QVERIFY(store.add(makeSong(QStringLiteral("s%1").arg(i), QStringLiteral("T")), i));
        }
        QCOMPARE(store.count(), PlayHistoryStore::kMaxEntries);
        // The oldest plays go away, one for each new play.
        QVERIFY(store.add(makeSong(QStringLiteral("new1"), QStringLiteral("T")), 100'000));
        QVERIFY(store.add(makeSong(QStringLiteral("new2"), QStringLiteral("T")), 100'001));
        QCOMPARE(store.count(), PlayHistoryStore::kMaxEntries);
        const QList<PlayHistoryEntry> entries = store.entries(SortSpec{SortField::Time, true});
        QCOMPARE(entries.first().song.id, QStringLiteral("new2"));
        QCOMPARE(entries.at(1).song.id, QStringLiteral("new1"));
        QCOMPARE(entries.last().song.id, QStringLiteral("s2"));
    }

    void clearRemovesAllPlaysAndTheNextPlayIsNew()
    {
        LibraryStore library;
        QVERIFY(library.open(QStringLiteral(":memory:")));
        PlayHistoryStore store(library);
        QVERIFY(store.add(makeSong(QStringLiteral("a"), QStringLiteral("A")), 1));
        QVERIFY(store.add(makeSong(QStringLiteral("b"), QStringLiteral("B")), 2));
        QVERIFY(store.clear());
        QCOMPARE(store.count(), 0);
        QVERIFY(store.entries(SortSpec{}).isEmpty());
        QVERIFY(store.add(makeSong(QStringLiteral("c"), QStringLiteral("C")), 3));
        QCOMPARE(idsOf(store.entries(SortSpec{})), list({"c"}));
    }

    void theHistoryStaysAfterANewStart()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        {
            LibraryStore library;
            QVERIFY(library.open(path));
            QVERIFY(PlayHistoryStore(library).add(makeSong(QStringLiteral("a"), QStringLiteral("A")), 7));
        }
        LibraryStore library;
        QVERIFY(library.open(path));
        const QList<PlayHistoryEntry> entries = PlayHistoryStore(library).entries(SortSpec{});
        QCOMPARE(idsOf(entries), list({"a"}));
        QCOMPARE(entries.first().playedAtMs, 7);
    }

    void aDatabaseOfTheOldVersionGetsTheTable()
    {
        QTemporaryDir directory;
        const QString path = directory.filePath(QStringLiteral("library.sqlite"));
        QVERIFY(makeDatabaseOfVersion(path, 11));
        LibraryStore library;
        QVERIFY2(library.open(path), qPrintable(library.lastError()));
        QVERIFY(PlayHistoryStore(library).add(makeSong(QStringLiteral("a"), QStringLiteral("A")), 1));
        QCOMPARE(PlayHistoryStore(library).count(), 1);
    }
};

QTEST_GUILESS_MAIN(TestPlayHistoryStore)
#include "tst_playhistorystore.moc"
