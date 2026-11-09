// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinelocalfiles.h"

#include <QSignalSpy>
#include <QTest>

using namespace Araeplay;

class TestOfflineLocalFiles : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void aSongHasAnAbsolutePathInTheFolderOfTheProfile()
    {
        OfflineLocalFiles files;
        files.setStorage(QStringLiteral("/data/offline"), QStringLiteral("profile-1"));
        const QString relative = OfflineStorage::relativeSongPath(QStringLiteral("song 1"), QStringLiteral("flac"));
        files.setFiles({{QStringLiteral("song 1"), relative}});
        QVERIFY(files.hasSong(QStringLiteral("song 1")));
        QCOMPARE(files.songPath(QStringLiteral("song 1")), QStringLiteral("/data/offline/profile-1/") + relative);
        QVERIFY(files.songPath(QStringLiteral("other")).isEmpty());
        QCOMPARE(files.count(), 1);
    }

    void aNewFolderChangesTheirPaths()
    {
        OfflineLocalFiles files;
        files.setStorage(QStringLiteral("/old"), QStringLiteral("p"));
        files.setFiles({{QStringLiteral("a"), OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"))}});
        QSignalSpy spy(&files, &OfflineLocalFiles::changed);
        files.setStorage(QStringLiteral("/new folder/ä"), QStringLiteral("p"));
        QCOMPARE(spy.size(), 1);
        QCOMPARE(spy.first().first().toStringList(), (QStringList{QStringLiteral("a")}));
        QVERIFY(files.songPath(QStringLiteral("a")).startsWith(QStringLiteral("/new folder/ä/p/media/")));
    }

    void withoutAFolderThereAreNoPaths()
    {
        OfflineLocalFiles files;
        files.setFiles({{QStringLiteral("a"), OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"))}});
        QVERIFY(files.songPath(QStringLiteral("a")).isEmpty());
        QVERIFY(files.coverPath(QStringLiteral("c")).isEmpty());
        files.setStorage(QStringLiteral("/x"), QStringLiteral("p"));
        QVERIFY(!files.songPath(QStringLiteral("a")).isEmpty());
        QVERIFY(!files.coverPath(QStringLiteral("c")).isEmpty());
        // A profile id that is not allowed gives no path.
        files.setStorage(QStringLiteral("/x"), QStringLiteral("../p"));
        QVERIFY(files.songPath(QStringLiteral("a")).isEmpty());
    }

    void aPathThatIsNotInTheLayoutIsLeftOut()
    {
        OfflineLocalFiles files;
        files.setStorage(QStringLiteral("/x"), QStringLiteral("p"));
        files.setFiles({{QStringLiteral("a"), QStringLiteral("../../etc/passwd")}, {QStringLiteral("b"), QString()}});
        QCOMPARE(files.count(), 0);
    }

    void theSignalNamesTheSongsThatChanged()
    {
        OfflineLocalFiles files;
        files.setStorage(QStringLiteral("/x"), QStringLiteral("p"));
        const auto path = [](const char *id) {
            return OfflineStorage::relativeSongPath(QString::fromLatin1(id), QStringLiteral("mp3"));
        };
        QSignalSpy spy(&files, &OfflineLocalFiles::changed);
        files.setFiles({{QStringLiteral("a"), path("a")}, {QStringLiteral("b"), path("b")}});
        QCOMPARE(spy.size(), 1);
        // The same list changes nothing.
        files.setFiles({{QStringLiteral("a"), path("a")}, {QStringLiteral("b"), path("b")}});
        QCOMPARE(spy.size(), 1);
        // One song goes, one comes.
        files.setFiles({{QStringLiteral("b"), path("b")}, {QStringLiteral("c"), path("c")}});
        QCOMPARE(spy.size(), 2);
        QStringList ids = spy.last().first().toStringList();
        ids.sort();
        QCOMPARE(ids, (QStringList{QStringLiteral("a"), QStringLiteral("c")}));
        files.remove(QStringLiteral("b"));
        QCOMPARE(spy.size(), 3);
        QVERIFY(!files.hasSong(QStringLiteral("b")));
        files.remove(QStringLiteral("b"));
        QCOMPARE(spy.size(), 3);
    }
};

QTEST_GUILESS_MAIN(TestOfflineLocalFiles)
#include "tst_offlinelocalfiles.moc"
