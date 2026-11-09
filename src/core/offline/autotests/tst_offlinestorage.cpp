// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/offline/offlinestorage.h"

#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

namespace
{
/// Make a file in the layout of a profile. The content has "size" bytes.
QString makeFile(const OfflineStorage &storage, const QString &relative, int size)
{
    const QString path = storage.absolutePath(relative);
    QString error;
    if (path.isEmpty() || !storage.writeFile(path, QByteArray(size, 'x'), &error)) {
        qWarning("%s", qPrintable(error));
        return QString();
    }
    return path;
}

/// All files below a folder, as paths relative to it, sorted.
QStringList filesBelow(const QString &folder)
{
    QStringList result;
    const QDir dir(folder);
    QDirIterator iterator(folder, QDir::Files | QDir::Hidden, QDirIterator::Subdirectories);
    while (iterator.hasNext()) {
        result.append(dir.relativeFilePath(iterator.next()));
    }
    result.sort();
    return result;
}
} // namespace

class TestOfflineStorage : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void theNameOfASongFileDoesNotComeFromTheServer()
    {
        const QString path = OfflineStorage::relativeSongPath(QStringLiteral("../../etc/passwd"), QStringLiteral("FLAC"));
        QVERIFY2(QRegularExpression(QStringLiteral("^media/[0-9a-f]{2}/[0-9a-f]{2}/[0-9a-f]{32}\\.flac$")).match(path).hasMatch(), qPrintable(path));
        QVERIFY(!path.contains(QLatin1String("..")));
        QVERIFY(!path.contains(QLatin1String("passwd")));
    }

    void thePathIsStableAndDiffersForEachId()
    {
        const QString a = OfflineStorage::relativeSongPath(QStringLiteral("abc"), QStringLiteral("mp3"));
        QCOMPARE(OfflineStorage::relativeSongPath(QStringLiteral("abc"), QStringLiteral("mp3")), a);
        QVERIFY(OfflineStorage::relativeSongPath(QStringLiteral("abd"), QStringLiteral("mp3")) != a);
        // Some file systems ignore the case of a name. The ids "aB" and "Ab" need two different names.
        QVERIFY(OfflineStorage::relativeSongPath(QStringLiteral("aB"), QStringLiteral("mp3")).toLower()
                != OfflineStorage::relativeSongPath(QStringLiteral("Ab"), QStringLiteral("mp3")).toLower());
    }

    void aSuffixThatIsNotSafeBecomesBin_data()
    {
        QTest::addColumn<QString>("suffix");
        QTest::addColumn<QString>("expected");
        QTest::newRow("empty") << QString() << QStringLiteral("bin");
        QTest::newRow("slash") << QStringLiteral("a/b") << QStringLiteral("bin");
        QTest::newRow("dots") << QStringLiteral("..") << QStringLiteral("bin");
        QTest::newRow("long") << QStringLiteral("abcdefghi") << QStringLiteral("bin");
        QTest::newRow("space") << QStringLiteral("m p3") << QStringLiteral("bin");
        QTest::newRow("upper case") << QStringLiteral("MP3") << QStringLiteral("mp3");
        QTest::newRow("eight") << QStringLiteral("abcdefgh") << QStringLiteral("abcdefgh");
    }
    void aSuffixThatIsNotSafeBecomesBin()
    {
        QFETCH(QString, suffix);
        QFETCH(QString, expected);
        QVERIFY(OfflineStorage::relativeSongPath(QStringLiteral("id"), suffix).endsWith(QLatin1Char('.') + expected));
    }

    void aCoverPathHasNoSuffix()
    {
        QVERIFY(QRegularExpression(QStringLiteral("^covers/[0-9a-f]{2}/[0-9a-f]{2}/[0-9a-f]{32}$")).match(OfflineStorage::relativeCoverPath(QStringLiteral("al-1"))).hasMatch());
    }

    void onlyAPathOfTheLayoutBecomesAbsolute_data()
    {
        QTest::addColumn<QString>("relative");
        QTest::addColumn<bool>("allowed");
        QTest::newRow("song") << OfflineStorage::relativeSongPath(QStringLiteral("s"), QStringLiteral("flac")) << true;
        QTest::newRow("cover") << OfflineStorage::relativeCoverPath(QStringLiteral("c")) << true;
        QTest::newRow("empty") << QString() << false;
        QTest::newRow("up") << QStringLiteral("../x") << false;
        QTest::newRow("up inside") << QStringLiteral("media/../../x") << false;
        QTest::newRow("absolute") << QStringLiteral("/etc/passwd") << false;
        QTest::newRow("other folder") << QStringLiteral("other/ab/cd/0123456789abcdef0123456789abcdef.mp3") << false;
        QTest::newRow("part file") << (OfflineStorage::relativeSongPath(QStringLiteral("s"), QStringLiteral("flac")) + QStringLiteral(".part")) << false;
    }
    void onlyAPathOfTheLayoutBecomesAbsolute()
    {
        QFETCH(QString, relative);
        QFETCH(bool, allowed);
        const OfflineStorage storage(QStringLiteral("/root"), QStringLiteral("p1"));
        const QString path = storage.absolutePath(relative);
        QCOMPARE(!path.isEmpty(), allowed);
        if (allowed) {
            QCOMPARE(path, QStringLiteral("/root/p1/") + relative);
        }
    }

    void aProfileIdThatIsNotSafeIsNotAllowed()
    {
        const QString relative = OfflineStorage::relativeSongPath(QStringLiteral("s"), QStringLiteral("flac"));
        for (const QString &id : {QString(), QStringLiteral("../x"), QStringLiteral("a/b"), QStringLiteral("a b")}) {
            const OfflineStorage storage(QStringLiteral("/root"), id);
            QVERIFY(!storage.isValid());
            QVERIFY(storage.profileDirectory().isEmpty());
            QVERIFY(storage.absolutePath(relative).isEmpty());
        }
        QVERIFY(OfflineStorage(QStringLiteral("/root"), QStringLiteral("3f2a-b_C")).isValid());
    }

    void aFileIsWrittenThroughAPartFile()
    {
        QTemporaryDir dir;
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        const QString finalPath = storage.absolutePath(OfflineStorage::relativeSongPath(QStringLiteral("s"), QStringLiteral("flac")));
        QString error;
        QVERIFY(storage.makeParentDirectory(finalPath, &error));

        const QString part = OfflineStorage::partPath(finalPath);
        QCOMPARE(part, finalPath + QStringLiteral(".part"));
        QFile file(part);
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write("hello");
        file.close();
        QVERIFY(!QFile::exists(finalPath)); // A reader sees no file until the commit.

        QVERIFY2(storage.commit(part, finalPath, 5, &error), qPrintable(error));
        QVERIFY(!QFile::exists(part));
        QFile result(finalPath);
        QVERIFY(result.open(QIODevice::ReadOnly));
        QCOMPARE(result.readAll(), QByteArray("hello"));
    }

    void aCommitReplacesAnExistingFile()
    {
        QTemporaryDir dir;
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        const QString finalPath = storage.absolutePath(OfflineStorage::relativeSongPath(QStringLiteral("s"), QStringLiteral("flac")));
        QString error;
        QVERIFY(storage.writeFile(finalPath, "old", &error));
        QVERIFY(storage.writeFile(finalPath, "new content", &error));
        QFile result(finalPath);
        QVERIFY(result.open(QIODevice::ReadOnly));
        QCOMPARE(result.readAll(), QByteArray("new content"));
        QVERIFY(storage.partFiles().isEmpty());
    }

    void aCommitWithAWrongSizeKeepsTheOldFileAndThePartFile()
    {
        QTemporaryDir dir;
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        const QString finalPath = storage.absolutePath(OfflineStorage::relativeSongPath(QStringLiteral("s"), QStringLiteral("flac")));
        QString error;
        QVERIFY(storage.writeFile(finalPath, "old", &error));

        const QString part = OfflineStorage::partPath(finalPath);
        QFile file(part);
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write("cut");
        file.close();

        QVERIFY(!storage.commit(part, finalPath, 100, &error));
        QVERIFY(!error.isEmpty());
        QVERIFY(QFile::exists(part));
        QFile result(finalPath);
        QVERIFY(result.open(QIODevice::ReadOnly));
        QCOMPARE(result.readAll(), QByteArray("old"));
        QVERIFY(!storage.commit(part + QStringLiteral("-none"), finalPath, -1, &error));
    }

    void aWriteInAFolderThatCannotBeMadeFails()
    {
        QTemporaryDir dir;
        QFile blocker(dir.filePath(QStringLiteral("p1")));
        QVERIFY(blocker.open(QIODevice::WriteOnly)); // A file where the folder of the profile shall be.
        blocker.close();
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        QString error;
        QVERIFY(!storage.writeFile(storage.absolutePath(OfflineStorage::relativeSongPath(QStringLiteral("s"), QStringLiteral("flac"))), "x", &error));
        QVERIFY(!error.isEmpty());
    }

    void removingAFileRemovesTheEmptyFoldersButNotMedia()
    {
        QTemporaryDir dir;
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        const QString first = makeFile(storage, OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3")), 3);
        QVERIFY(!first.isEmpty());
        QString error;
        QVERIFY(storage.removeFile(first, &error));
        QVERIFY(!QFile::exists(first));
        QVERIFY(QDir(storage.profileDirectory() + QStringLiteral("/media")).exists());
        QCOMPARE(QDir(storage.profileDirectory() + QStringLiteral("/media")).entryList(QDir::Dirs | QDir::NoDotAndDotDot).size(), 0);
        QVERIFY(storage.removeFile(first, &error)); // A file that is not there is no error.
    }

    void aFolderWithAnotherFileStays()
    {
        QTemporaryDir dir;
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        const QString relative = OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"));
        const QString first = makeFile(storage, relative, 3);
        QFile other(QFileInfo(first).absolutePath() + QStringLiteral("/other.txt"));
        QVERIFY(other.open(QIODevice::WriteOnly));
        other.close();
        QString error;
        QVERIFY(storage.removeFile(first, &error));
        QVERIFY(other.exists());
    }

    void theUsedSizeCountsAllFilesOfTheProfile()
    {
        QTemporaryDir dir;
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        const OfflineStorage second(dir.path(), QStringLiteral("p2"));
        QCOMPARE(storage.usedBytes(), 0);
        makeFile(storage, OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3")), 10);
        makeFile(storage, OfflineStorage::relativeCoverPath(QStringLiteral("c")), 5);
        makeFile(second, OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3")), 100);
        QCOMPARE(storage.usedBytes(), 15);
        QCOMPARE(second.usedBytes(), 100);
    }

    void orphansAndPartFilesAreListed()
    {
        QTemporaryDir dir;
        const OfflineStorage storage(dir.path(), QStringLiteral("p1"));
        const QString known = OfflineStorage::relativeSongPath(QStringLiteral("known"), QStringLiteral("mp3"));
        const QString orphan = OfflineStorage::relativeSongPath(QStringLiteral("orphan"), QStringLiteral("flac"));
        makeFile(storage, known, 1);
        makeFile(storage, orphan, 1);
        const QString partFinal = storage.absolutePath(OfflineStorage::relativeSongPath(QStringLiteral("running"), QStringLiteral("mp3")));
        QString error;
        QVERIFY(storage.makeParentDirectory(partFinal, &error));
        QFile part(OfflineStorage::partPath(partFinal));
        QVERIFY(part.open(QIODevice::WriteOnly));
        part.close();

        QCOMPARE(storage.orphanFiles({known}), QStringList{orphan});
        QCOMPARE(storage.orphanFiles({known, orphan}), QStringList());
        QCOMPARE(storage.partFiles().size(), 1);
        QVERIFY(storage.partFiles().first().endsWith(QStringLiteral(".mp3.part")));
        QVERIFY(storage.orphanFiles({}).filter(QStringLiteral(".part")).isEmpty());
    }

    void aRootIsChecked()
    {
        QTemporaryDir dir;
        QCOMPARE(OfflineStorage::checkRoot(dir.path(), false), OfflineStorage::RootProblem::None);
        QCOMPARE(OfflineStorage::checkRoot(QStringLiteral("relative"), false), OfflineStorage::RootProblem::NotAbsolute);

        const QString file = dir.filePath(QStringLiteral("a-file"));
        QFile f(file);
        QVERIFY(f.open(QIODevice::WriteOnly));
        f.close();
        QCOMPARE(OfflineStorage::checkRoot(file, false), OfflineStorage::RootProblem::NotADirectory);

        const QString nested = dir.filePath(QStringLiteral("new/nested"));
        QCOMPARE(OfflineStorage::checkRoot(nested, false), OfflineStorage::RootProblem::None);
        QVERIFY(!QFileInfo::exists(nested)); // No creation without the flag.
        QCOMPARE(OfflineStorage::checkRoot(nested, true), OfflineStorage::RootProblem::None);
        QVERIFY(QFileInfo(nested).isDir());
        QCOMPARE(OfflineStorage::checkRoot(file + QStringLiteral("/below"), true), OfflineStorage::RootProblem::CannotCreate);
    }

    void aFolderThatCannotBeWrittenIsFound()
    {
        QTemporaryDir dir;
        const QString locked = dir.filePath(QStringLiteral("locked"));
        QVERIFY(QDir().mkpath(locked));
        QVERIFY(QFile::setPermissions(locked, QFileDevice::ReadOwner | QFileDevice::ExeOwner));
        const QFileInfo info(locked);
        if (info.isWritable()) {
            QFile::setPermissions(locked, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
            QSKIP("The process can write to a read-only folder (for example as root).");
        }
        QCOMPARE(OfflineStorage::checkRoot(locked, false), OfflineStorage::RootProblem::NotWritable);
        QVERIFY(QFile::setPermissions(locked, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner));
    }

    void theFreeSpaceIsKnownAlsoForAFolderThatDoesNotExist()
    {
        QTemporaryDir dir;
        QVERIFY(OfflineStorage::freeBytes(dir.path()) > 0);
        QVERIFY(OfflineStorage::freeBytes(dir.filePath(QStringLiteral("a/b/c"))) > 0);
    }

    // The move.

    void copyRootCopiesTheFilesOfAllProfilesAndKeepsTheOldFiles()
    {
        QTemporaryDir from;
        QTemporaryDir to;
        const OfflineStorage one(from.path(), QStringLiteral("p1"));
        const OfflineStorage two(from.path(), QStringLiteral("p2"));
        const QString songA = OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"));
        const QString songB = OfflineStorage::relativeSongPath(QStringLiteral("b"), QStringLiteral("flac"));
        const QString cover = OfflineStorage::relativeCoverPath(QStringLiteral("c"));
        QVERIFY(!makeFile(one, songA, 1000).isEmpty());
        QVERIFY(!makeFile(one, cover, 10).isEmpty());
        QVERIFY(!makeFile(two, songB, 2000).isEmpty());
        QFile foreign(from.filePath(QStringLiteral("notes.txt")));
        QVERIFY(foreign.open(QIODevice::WriteOnly));
        foreign.close();
        const QStringList before = filesBelow(from.path());

        QList<OfflineStorage::MoveProgress> steps;
        const OfflineStorage::MoveResult result = OfflineStorage::copyRoot(
            from.path(),
            to.path(),
            [&](const OfflineStorage::MoveProgress &progress) {
                steps.append(progress);
            },
            {});
        QVERIFY2(result.ok, qPrintable(result.error));
        QCOMPARE(result.progress.filesDone, 3);
        QCOMPARE(result.progress.filesTotal, 3);
        QCOMPARE(result.progress.bytesDone, 3010);
        QCOMPARE(steps.size(), 3);
        QCOMPARE(steps.last().bytesDone, 3010);
        QCOMPARE(filesBelow(from.path()), before); // Nothing is removed yet.
        QStringList expected{QStringLiteral("p1/") + cover, QStringLiteral("p1/") + songA, QStringLiteral("p2/") + songB};
        expected.sort();
        QCOMPARE(filesBelow(to.path()), expected);
        QVERIFY(QFile::exists(OfflineStorage(to.path(), QStringLiteral("p1")).absolutePath(songA)));
        QVERIFY(QFile::exists(OfflineStorage(to.path(), QStringLiteral("p1")).absolutePath(cover)));
        QVERIFY(QFile::exists(OfflineStorage(to.path(), QStringLiteral("p2")).absolutePath(songB)));
        QCOMPARE(QFileInfo(OfflineStorage(to.path(), QStringLiteral("p2")).absolutePath(songB)).size(), 2000);
        QVERIFY(!QFile::exists(to.filePath(QStringLiteral("notes.txt")))); // A file that is not an offline file is not copied.
        QVERIFY(OfflineStorage(to.path(), QStringLiteral("p1")).partFiles().isEmpty());
    }

    void removeRootRemovesOnlyOfflineFiles()
    {
        QTemporaryDir root;
        const OfflineStorage one(root.path(), QStringLiteral("p1"));
        const QString song = OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"));
        makeFile(one, song, 5);
        const QString partFinal = one.absolutePath(OfflineStorage::relativeSongPath(QStringLiteral("b"), QStringLiteral("mp3")));
        QString error;
        QVERIFY(one.makeParentDirectory(partFinal, &error));
        QFile part(OfflineStorage::partPath(partFinal));
        QVERIFY(part.open(QIODevice::WriteOnly));
        part.close();
        QFile foreign(root.filePath(QStringLiteral("notes.txt")));
        QVERIFY(foreign.open(QIODevice::WriteOnly));
        foreign.close();

        QVERIFY2(OfflineStorage::removeRoot(root.path(), &error), qPrintable(error));
        QCOMPARE(filesBelow(root.path()), QStringList{QStringLiteral("notes.txt")});
        QVERIFY(!QDir(one.profileDirectory()).exists());
    }

    void aCancelInTheMiddleLeavesTheOldFolderCompleteAndTheNewFolderEmpty()
    {
        QTemporaryDir from;
        QTemporaryDir to;
        const OfflineStorage one(from.path(), QStringLiteral("p1"));
        for (const char *id : {"a", "b", "c", "d"}) {
            QVERIFY(!makeFile(one, OfflineStorage::relativeSongPath(QString::fromLatin1(id), QStringLiteral("mp3")), 100).isEmpty());
        }
        const QStringList before = filesBelow(from.path());

        int done = 0;
        const OfflineStorage::MoveResult result = OfflineStorage::copyRoot(
            from.path(),
            to.path(),
            [&](const OfflineStorage::MoveProgress &progress) {
                done = progress.filesDone;
            },
            [&]() {
                return done >= 2; // Stop after two files are copied.
            });
        QVERIFY(!result.ok);
        QVERIFY(result.cancelled);
        QCOMPARE(done, 2);
        QCOMPARE(filesBelow(from.path()), before);
        QVERIFY(filesBelow(to.path()).isEmpty());
        QVERIFY(QDir(to.path()).entryList(QDir::Dirs | QDir::NoDotAndDotDot).isEmpty());
    }

    void aFailureInTheMiddleLeavesTheOldFolderCompleteAndTheNewFolderEmpty()
    {
        QTemporaryDir from;
        QTemporaryDir to;
        const OfflineStorage source(from.path(), QStringLiteral("p1"));
        QStringList relatives;
        for (const char *id : {"a", "b", "c", "d"}) {
            relatives.append(OfflineStorage::relativeSongPath(QString::fromLatin1(id), QStringLiteral("mp3")));
            QVERIFY(!makeFile(source, relatives.last(), 100).isEmpty());
        }
        const QStringList before = filesBelow(from.path());
        // A folder where the new file shall be. The copy of this file fails. The order of the files is not fixed.
        const QString blocked = OfflineStorage(to.path(), QStringLiteral("p1")).absolutePath(relatives.at(2));
        QVERIFY(QDir().mkpath(blocked));

        const OfflineStorage::MoveResult result = OfflineStorage::copyRoot(from.path(), to.path(), {}, {});
        QVERIFY(!result.ok);
        QVERIFY(!result.cancelled);
        QVERIFY(!result.error.isEmpty());
        QCOMPARE(filesBelow(from.path()), before);
        QVERIFY(filesBelow(to.path()).isEmpty()); // The files that were copied before the failure are removed.
        QVERIFY(QFileInfo(blocked).isDir());
    }

    void aFileThatIsAlreadyInTheNewFolderStaysAfterAFailure()
    {
        QTemporaryDir from;
        QTemporaryDir to;
        const OfflineStorage source(from.path(), QStringLiteral("p1"));
        const OfflineStorage target(to.path(), QStringLiteral("p1"));
        const QString relative = OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"));
        const QString other = OfflineStorage::relativeSongPath(QStringLiteral("b"), QStringLiteral("mp3"));
        makeFile(source, relative, 50);
        makeFile(source, other, 50);
        makeFile(target, relative, 50); // The same size: a file of an earlier move.

        const OfflineStorage::MoveResult cancelled = OfflineStorage::copyRoot(from.path(), to.path(), {}, [] {
            return true;
        });
        QVERIFY(cancelled.cancelled);
        QVERIFY(QFile::exists(target.absolutePath(relative)));
        QVERIFY(!QFile::exists(target.absolutePath(other)));

        const OfflineStorage::MoveResult again = OfflineStorage::copyRoot(from.path(), to.path(), {}, {});
        QVERIFY2(again.ok, qPrintable(again.error));
        QVERIFY(QFile::exists(target.absolutePath(other)));
    }

    void aFileInTheNewFolderWithAnotherSizeStopsTheMove()
    {
        QTemporaryDir from;
        QTemporaryDir to;
        const OfflineStorage source(from.path(), QStringLiteral("p1"));
        const OfflineStorage target(to.path(), QStringLiteral("p1"));
        const QString relative = OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"));
        makeFile(source, relative, 50);
        makeFile(target, relative, 7);
        const OfflineStorage::MoveResult result = OfflineStorage::copyRoot(from.path(), to.path(), {}, {});
        QVERIFY(!result.ok);
        QCOMPARE(QFileInfo(target.absolutePath(relative)).size(), 7); // The file of the new folder is not changed.
    }

    void theNewFolderShallNotBeTheOldOneOrInsideIt()
    {
        QTemporaryDir from;
        const OfflineStorage source(from.path(), QStringLiteral("p1"));
        makeFile(source, OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3")), 5);
        QVERIFY(!OfflineStorage::copyRoot(from.path(), from.path(), {}, {}).ok);
        QVERIFY(!OfflineStorage::copyRoot(from.path(), from.filePath(QStringLiteral("inside")), {}, {}).ok);
        QVERIFY(!OfflineStorage::copyRoot(from.filePath(QStringLiteral("p1")), from.path(), {}, {}).ok);
        QVERIFY(!QDir(from.filePath(QStringLiteral("inside"))).exists() || filesBelow(from.filePath(QStringLiteral("inside"))).isEmpty());
    }

    void theMoveIsFollowedByTheRemovalOfTheOldFiles()
    {
        QTemporaryDir from;
        QTemporaryDir to;
        const OfflineStorage source(from.path(), QStringLiteral("p1"));
        const QString relative = OfflineStorage::relativeSongPath(QStringLiteral("a"), QStringLiteral("mp3"));
        makeFile(source, relative, 5);
        const OfflineStorage::MoveResult result = OfflineStorage::copyRoot(from.path(), to.path(), {}, {});
        QVERIFY(result.ok);
        QString error;
        QVERIFY(OfflineStorage::removeRoot(from.path(), &error));
        QVERIFY(filesBelow(from.path()).isEmpty());
        QCOMPARE(QFileInfo(OfflineStorage(to.path(), QStringLiteral("p1")).absolutePath(relative)).size(), 5);
    }
};

QTEST_GUILESS_MAIN(TestOfflineStorage)
#include "tst_offlinestorage.moc"
