// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/library/librarystore.h"
#include "core/offline/offlinestore.h"

#include <QDir>
#include <QFile>
#include <QRegularExpression>
#include <QSqlDatabase>
#include <QSqlError>
#include <QSqlQuery>
#include <QTemporaryDir>
#include <QTest>

using namespace Araeplay;

namespace
{
QStringList ids(std::initializer_list<const char *> items)
{
    QStringList result;
    for (const char *item : items) {
        result.append(QString::fromLatin1(item));
    }
    return result;
}

QStringList sorted(QStringList list)
{
    list.sort();
    return list;
}

/// The first column of the rows of a statement, as text.
QStringList column(const LibraryStore &library, const QString &sql)
{
    QStringList values;
    QSqlQuery query(library.connection());
    if (!query.exec(sql)) {
        qWarning("%s", qPrintable(query.lastError().text()));
    }
    while (query.next()) {
        values.append(query.value(0).toString());
    }
    return values;
}

FinishedFile finished(const QString &songId, const QString &quality = QStringLiteral("original"), const QString &path = QString())
{
    FinishedFile file;
    file.songId = songId;
    file.path = path.isEmpty() ? QStringLiteral("media/00/00/") + songId + QStringLiteral(".flac") : path;
    file.size = 1000;
    file.suffix = QStringLiteral("flac");
    file.contentType = QStringLiteral("audio/flac");
    file.quality = quality;
    file.server = {1000, QStringLiteral("flac"), QStringLiteral("2026-01-01T00:00:00Z")};
    return file;
}

Song makeSong(const QString &id, const QString &albumId, const QString &artistId, const QString &coverArtId = {})
{
    Song song;
    song.id = id;
    song.title = QStringLiteral("title ") + id;
    song.albumId = albumId;
    song.albumName = QStringLiteral("album ") + albumId;
    song.artistId = artistId;
    song.coverArtId = coverArtId;
    return song;
}

Album makeAlbum(const QString &id, const QString &artistId, const QString &coverArtId = {})
{
    Album album;
    album.id = id;
    album.name = QStringLiteral("album ") + id;
    album.artistId = artistId;
    album.coverArtId = coverArtId;
    return album;
}

Artist makeArtist(const QString &id)
{
    Artist artist;
    artist.id = id;
    artist.name = QStringLiteral("artist ") + id;
    return artist;
}
} // namespace

class TestOfflineStore : public QObject
{
    Q_OBJECT

private:
    /// A store in memory for each test.
    struct Fixture {
        Fixture()
        {
            if (!library.open(QStringLiteral(":memory:"))) {
                qFatal("%s", qPrintable(library.lastError()));
            }
        }
        LibraryStore library;
        OfflineStore store{library};
    };

private Q_SLOTS:
    void thePartValidatorStaysUntilTheFileIsFinalOrTheSongChanges()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QStringLiteral("c1")));
        QVERIFY(f.store.markDownloading(QStringLiteral("s1")));
        QVERIFY(f.store.setPartValidator(QStringLiteral("s1"), QStringLiteral("Thu, 01 Oct 2026 08:00:00 GMT")));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->partValidator, QStringLiteral("Thu, 01 Oct 2026 08:00:00 GMT"));
        // A stop and a new start keep the validator, because the part file stays too.
        QVERIFY(f.store.resetInterrupted());
        QCOMPARE(f.store.file(QStringLiteral("s1"))->partValidator, QStringLiteral("Thu, 01 Oct 2026 08:00:00 GMT"));

        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.file(QStringLiteral("s1"))->partValidator.isEmpty());

        QVERIFY(f.store.setPartValidator(QStringLiteral("s1"), QStringLiteral("x")));
        QVERIFY(f.store.markChanged(QStringLiteral("s1")));
        QVERIFY(f.store.file(QStringLiteral("s1"))->partValidator.isEmpty());
    }

    void aLostFileLeavesNoPathAndIsQueuedAgain()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QStringLiteral("c1")));
        QVERIFY(f.store.pinSong(QStringLiteral("s2"), QStringLiteral("Two"), QStringLiteral("c2")));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s2"))));
        QCOMPARE(f.store.playablePaths().size(), 2);
        QCOMPARE(f.store.playablePaths().value(QStringLiteral("s1")), QStringLiteral("media/00/00/s1.flac"));

        QVERIFY(f.store.markFileLost(QStringLiteral("s1")));
        const OfflineFile file = *f.store.file(QStringLiteral("s1"));
        QVERIFY(!file.hasFile());
        QCOMPARE(file.state, FileState::Queued);
        QCOMPARE(file.size, qint64(0));
        QVERIFY(file.quality.isEmpty());
        QVERIFY(!f.store.playableFile(QStringLiteral("s1")));
        QCOMPARE(f.store.playablePaths().keys(), (QStringList{QStringLiteral("s2")}));
        QCOMPARE(f.store.filesToDownload(10).size(), 1);
        // A record without a file does not change.
        QVERIFY(f.store.markFileLost(QStringLiteral("s1")));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Queued);
    }

    void onlyNeededSongsAreInThePlayablePaths()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QStringLiteral("c1")));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.unpin(PinKind::Song, QStringLiteral("s1")));
        QVERIFY(f.store.playablePaths().isEmpty());
    }

    void aStoredTextThatIsNotACodeReadsAsUnknown()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QStringLiteral("c1")));
        QVERIFY(f.store.markFailed(QStringLiteral("s1"), OfflineError(OfflineError::Code::HttpError, 503)));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->error, OfflineError(OfflineError::Code::HttpError, 503));
        QSqlQuery query(f.library.connection());
        QVERIFY(query.exec(QStringLiteral("UPDATE offline_file SET error = 'The server answered with the HTTP status 500.'")));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->error.code(), OfflineError::Code::Unknown);
        QVERIFY(f.store.markDownloading(QStringLiteral("s1")));
        QVERIFY(f.store.file(QStringLiteral("s1"))->error.isNone());
    }

    void aStoppedDownloadGoesBackToTheQueueAndKeepsItsPartInformation()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QStringLiteral("c1")));
        QVERIFY(f.store.markDownloading(QStringLiteral("s1")));
        QVERIFY(f.store.setPartValidator(QStringLiteral("s1"), QStringLiteral("v")));
        QVERIFY(f.store.requeue(QStringLiteral("s1")));
        const OfflineFile file = *f.store.file(QStringLiteral("s1"));
        QCOMPARE(file.state, FileState::Queued);
        QCOMPARE(file.partValidator, QStringLiteral("v"));
        // Only a running download goes back. A failed file stays failed.
        QVERIFY(f.store.markFailed(QStringLiteral("s1"), OfflineError(OfflineError::Code::Network)));
        QVERIFY(f.store.requeue(QStringLiteral("s1")));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Failed);
    }

    void theCountsOfTheNeededFilesHaveTheSizes()
    {
        Fixture f;
        Song one = makeSong(QStringLiteral("s1"), QStringLiteral("al"), QStringLiteral("ar"));
        one.size = 500;
        Song two = makeSong(QStringLiteral("s2"), QStringLiteral("al"), QStringLiteral("ar"));
        two.size = 700;
        Song three = makeSong(QStringLiteral("s3"), QStringLiteral("al"), QStringLiteral("ar"));
        three.size = 900;
        QVERIFY(f.library.upsertSongs({one, two, three}, 1));
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("al"), QStringLiteral("Album"), {}, ids({"s1", "s2", "s3"})));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.markDownloading(QStringLiteral("s2")));
        QVERIFY(f.store.markFailed(QStringLiteral("s3"), OfflineError(OfflineError::Code::Network)));

        OfflineFileCounts counts = f.store.fileCounts();
        QCOMPARE(counts.queued, 0);
        QCOMPARE(counts.downloading, 1);
        QCOMPARE(counts.ready, 1);
        QCOMPARE(counts.failed, 1);
        QCOMPARE(counts.readyBytes, 1000);
        QCOMPARE(counts.pendingBytes, 1600);

        // A song that no pin needs is not counted.
        QVERIFY(f.store.setMembers(PinKind::Album, QStringLiteral("al"), ids({"s1"})));
        counts = f.store.fileCounts();
        QCOMPARE(counts.downloading + counts.failed, 0);
        QCOMPARE(counts.ready, 1);
        QCOMPARE(counts.pendingBytes, 0);
    }

    void theStateOfTheNeededSongsIsReadInOneQuery()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("al"), QStringLiteral("Album"), {}, ids({"queued", "ready", "failed", "failedWithFile", "dropped"})));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("ready"))));
        QVERIFY(f.store.markFailed(QStringLiteral("failed"), OfflineError(OfflineError::Code::Network)));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("failedWithFile"))));
        QVERIFY(f.store.markFailed(QStringLiteral("failedWithFile"), OfflineError(OfflineError::Code::HttpError, 503)));
        // The record of a song that no pin needs stays until its file is removed. It is not in the result.
        QVERIFY(f.store.setMembers(PinKind::Album, QStringLiteral("al"), ids({"queued", "ready", "failed", "failedWithFile"})));
        QVERIFY(f.store.file(QStringLiteral("dropped")).has_value());

        const QHash<QString, OfflineStore::NeededSong> songs = f.store.neededSongs();
        QCOMPARE(songs.size(), 4);
        QVERIFY(!songs.contains(QStringLiteral("dropped")));

        const OfflineStore::NeededSong queued = songs.value(QStringLiteral("queued"));
        QCOMPARE(queued.state, FileState::Queued);
        QVERIFY(!queued.hasFile);
        QVERIFY(queued.error.isNone());

        const OfflineStore::NeededSong ready = songs.value(QStringLiteral("ready"));
        QCOMPARE(ready.state, FileState::Ready);
        QVERIFY(ready.hasFile);
        QVERIFY(ready.error.isNone());

        const OfflineStore::NeededSong failed = songs.value(QStringLiteral("failed"));
        QCOMPARE(failed.state, FileState::Failed);
        QVERIFY(!failed.hasFile);
        QCOMPARE(failed.error, OfflineError(OfflineError::Code::Network));

        const OfflineStore::NeededSong failedWithFile = songs.value(QStringLiteral("failedWithFile"));
        QCOMPARE(failedWithFile.state, FileState::Failed);
        QVERIFY(failedWithFile.hasFile);
        QCOMPARE(failedWithFile.error, OfflineError(OfflineError::Code::HttpError, 503));
    }

    void aPinGetsANewNameAndCover()
    {
        Fixture f;
        QVERIFY(!f.store.updatePinInfo(PinKind::Album, QStringLiteral("al"), QStringLiteral("x"), QStringLiteral("y")));
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("al"), QStringLiteral("Old"), QStringLiteral("c1"), ids({"s1"})));
        const qint64 pinnedAt = f.store.pinById(PinKind::Album, QStringLiteral("al"))->pinnedAt;
        QVERIFY(f.store.updatePinInfo(PinKind::Album, QStringLiteral("al"), QStringLiteral("New"), QStringLiteral("c2")));
        const OfflinePin pin = *f.store.pinById(PinKind::Album, QStringLiteral("al"));
        QCOMPARE(pin.name, QStringLiteral("New"));
        QCOMPARE(pin.coverArtId, QStringLiteral("c2"));
        QCOMPARE(pin.pinnedAt, pinnedAt);
        QCOMPARE(f.store.memberSongIds(PinKind::Album, QStringLiteral("al")), ids({"s1"}));
    }

    void aPinnedSongIsNeededAndQueued()
    {
        Fixture f;
        QVERIFY(!f.store.isNeeded(QStringLiteral("s1")));
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QStringLiteral("c1")));
        QVERIFY(f.store.isNeeded(QStringLiteral("s1")));
        QCOMPARE(f.store.neededSongIds(), ids({"s1"}));

        const std::optional<OfflineFile> file = f.store.file(QStringLiteral("s1"));
        QVERIFY(file);
        QCOMPARE(file->state, FileState::Queued);
        QCOMPARE(file->remote, RemoteState::Current);
        QVERIFY(!file->hasFile());
        QVERIFY(file->requestedAt > 0);
        QCOMPARE(f.store.filesToDownload(10).size(), 1);
        QVERIFY(!f.store.playableFile(QStringLiteral("s1")));
    }

    void aPinNeedsAnId()
    {
        Fixture f;
        QVERIFY(!f.store.pin(PinKind::Album, QString(), QStringLiteral("x"), QString(), ids({"s1"})));
        QVERIFY(!f.store.lastError().isEmpty());
        QVERIFY(f.store.pins().isEmpty());
    }

    void twoPinsThatShareASongKeepOneRecord()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Album"), QString(), ids({"s1", "s2"})));
        QVERIFY(f.store.pin(PinKind::Playlist, QStringLiteral("p1"), QStringLiteral("List"), QString(), ids({"s2", "s3"})));
        QCOMPARE(f.store.neededSongIds(), ids({"s1", "s2", "s3"}));
        QCOMPARE(f.store.filesToDownload(10).size(), 3); // One record for s2.

        QVERIFY(f.store.unpin(PinKind::Album, QStringLiteral("a1")));
        QVERIFY(f.store.isNeeded(QStringLiteral("s2"))); // The playlist needs it.
        QVERIFY(!f.store.isNeeded(QStringLiteral("s1")));
        QCOMPARE(f.store.neededSongIds(), ids({"s2", "s3"}));
        QCOMPARE(f.store.filesToRemove().size(), 1);
        QCOMPARE(f.store.filesToRemove().first().songId, QStringLiteral("s1"));

        QVERIFY(f.store.unpin(PinKind::Playlist, QStringLiteral("p1")));
        QVERIFY(f.store.neededSongIds().isEmpty());
        QCOMPARE(f.store.filesToRemove().size(), 3);
    }

    void aSongThatIsRemovedFromItsPinsIsNotNeededAndCanBeRemoved()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Album"), QString(), ids({"s1"})));
        QVERIFY(!f.store.removeFile(QStringLiteral("s1")));
        QVERIFY(!f.store.lastError().isEmpty());
        QVERIFY(f.store.file(QStringLiteral("s1")));

        QVERIFY(f.store.unpin(PinKind::Album, QStringLiteral("a1")));
        QVERIFY(f.store.file(QStringLiteral("s1"))); // The record stays until the file is removed from the disk.
        QVERIFY(f.store.removeFile(QStringLiteral("s1")));
        QVERIFY(!f.store.file(QStringLiteral("s1")));
        QVERIFY(f.store.removeFile(QStringLiteral("s1"))); // No record is no error.
    }

    void aSongPinnedAloneAndLaterInAnAlbumIsKeptWhenTheAlbumLosesIt()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Album"), QString(), ids({"s1", "s2"})));

        // The server removed s1 from the album.
        QVERIFY(f.store.setMembers(PinKind::Album, QStringLiteral("a1"), ids({"s2"})));
        QVERIFY(f.store.isNeeded(QStringLiteral("s1")));
        QVERIFY(f.store.filesToRemove().isEmpty());

        // The user removes the album. The song pin stays.
        QVERIFY(f.store.unpin(PinKind::Album, QStringLiteral("a1")));
        QVERIFY(f.store.isNeeded(QStringLiteral("s1")));
        QCOMPARE(f.store.filesToRemove().size(), 1);
        QCOMPARE(f.store.filesToRemove().first().songId, QStringLiteral("s2"));

        // Only the unpin of the song frees it.
        QVERIFY(f.store.unpin(PinKind::Song, QStringLiteral("s1")));
        QVERIFY(!f.store.isNeeded(QStringLiteral("s1")));
    }

    void aSongPinnedInAnAlbumAndLaterAloneIsKeptWhenTheAlbumIsUnpinned()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Album"), QString(), ids({"s1", "s2"})));
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.unpin(PinKind::Album, QStringLiteral("a1")));
        QVERIFY(f.store.isNeeded(QStringLiteral("s1")));
        QVERIFY(!f.store.isNeeded(QStringLiteral("s2")));
    }

    void aSongThatIsPinnedAndFinishedKeepsItsFileWhenAnotherPinIsAdded()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Album"), QString(), ids({"s1", "s2"})));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Ready); // The new pin does not queue the song again.
        QCOMPARE(f.store.filesToDownload(10).size(), 1);
        QCOMPARE(f.store.filesToDownload(10).first().songId, QStringLiteral("s2"));
    }

    void aSongThatIsUnpinnedAndPinnedAgainKeepsItsRecord()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.unpin(PinKind::Song, QStringLiteral("s1")));
        QVERIFY(!f.store.playableFile(QStringLiteral("s1"))); // Not needed: not offline.
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.playableFile(QStringLiteral("s1")));
        QVERIFY(f.store.filesToRemove().isEmpty());
    }

    void membersCanChangeAndAPlaylistMayHoldASongTwice()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Playlist, QStringLiteral("p1"), QStringLiteral("List"), QString(), ids({"s2", "s1", "s2", "s3"})));
        QCOMPARE(f.store.memberSongIds(PinKind::Playlist, QStringLiteral("p1")), ids({"s2", "s1", "s3"}));
        QCOMPARE(f.store.pinById(PinKind::Playlist, QStringLiteral("p1"))->songCount, 3);

        QVERIFY(f.store.setMembers(PinKind::Playlist, QStringLiteral("p1"), ids({"s3", "s4"})));
        QCOMPARE(f.store.memberSongIds(PinKind::Playlist, QStringLiteral("p1")), ids({"s3", "s4"}));
        QCOMPARE(sorted(QStringList{f.store.filesToRemove().at(0).songId, f.store.filesToRemove().at(1).songId}), ids({"s1", "s2"}));
        QCOMPARE(f.store.filesToDownload(10).size(), 2); // s3 and s4. s1 and s2 are not needed.
    }

    void membersOfAPinThatDoesNotExistCannotBeSet()
    {
        Fixture f;
        QVERIFY(!f.store.setMembers(PinKind::Album, QStringLiteral("none"), ids({"s1"})));
        QVERIFY(f.store.neededSongIds().isEmpty());
    }

    void aPinOfAnotherKindWithTheSameIdIsAnotherPin()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("x"), QStringLiteral("A"), QString(), ids({"s1"})));
        QVERIFY(f.store.pin(PinKind::Playlist, QStringLiteral("x"), QStringLiteral("P"), QString(), ids({"s2"})));
        QCOMPARE(f.store.pins().size(), 2);
        QVERIFY(f.store.unpin(PinKind::Album, QStringLiteral("x")));
        QCOMPARE(f.store.neededSongIds(), ids({"s2"}));
    }

    void pinningAgainUpdatesTheNameAndKeepsTheTime()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Old"), QStringLiteral("c1"), ids({"s1"})));
        const qint64 first = f.store.pinById(PinKind::Album, QStringLiteral("a1"))->pinnedAt;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("New"), QStringLiteral("c2"), ids({"s1", "s2"})));
        const std::optional<OfflinePin> pin = f.store.pinById(PinKind::Album, QStringLiteral("a1"));
        QCOMPARE(pin->name, QStringLiteral("New"));
        QCOMPARE(pin->coverArtId, QStringLiteral("c2"));
        QCOMPARE(pin->pinnedAt, first);
        QCOMPARE(pin->songCount, 2);
    }

    void theStatesOfADownload()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.markDownloading(QStringLiteral("s1")));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Downloading);
        QVERIFY(f.store.filesToDownload(10).isEmpty());
        QVERIFY(f.store.setProgress(QStringLiteral("s1"), 400));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->bytesDone, 400);

        QVERIFY(f.store.markFailed(QStringLiteral("s1"), OfflineError(OfflineError::Code::Network)));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Failed);
        QCOMPARE(f.store.file(QStringLiteral("s1"))->error, OfflineError(OfflineError::Code::Network));
        QVERIFY(f.store.filesToDownload(10).isEmpty()); // A failure does not start again by itself.
        QVERIFY(f.store.setProgress(QStringLiteral("s1"), 999)); // No effect: the state is not Downloading.
        QCOMPARE(f.store.file(QStringLiteral("s1"))->bytesDone, 400);

        QVERIFY(f.store.retryFailed());
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Queued);
        QVERIFY(f.store.file(QStringLiteral("s1"))->error.isNone());
        QCOMPARE(f.store.filesToDownload(10).size(), 1);

        QVERIFY(f.store.markDownloading(QStringLiteral("s1")));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        const std::optional<OfflineFile> ready = f.store.file(QStringLiteral("s1"));
        QCOMPARE(ready->state, FileState::Ready);
        QVERIFY(ready->hasFile());
        QCOMPARE(ready->size, 1000);
        QCOMPARE(ready->bytesDone, 1000);
        QCOMPARE(ready->quality, QStringLiteral("original"));
        QCOMPARE(ready->server.marker, QStringLiteral("2026-01-01T00:00:00Z"));
        QCOMPARE(ready->contentType, QStringLiteral("audio/flac"));
        QVERIFY(ready->finishedAt > 0);
        QVERIFY(f.store.playableFile(QStringLiteral("s1")));
        QCOMPARE(f.store.playableSongIds(), ids({"s1"}));
    }

    void aDownloadThatWasRunningIsQueuedAgainAfterARestart()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("A"), QString(), ids({"s1", "s2"})));
        QVERIFY(f.store.markDownloading(QStringLiteral("s1")));
        QVERIFY(f.store.markFailed(QStringLiteral("s2"), OfflineError(OfflineError::Code::Network)));
        QVERIFY(f.store.resetInterrupted());
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Queued);
        QCOMPARE(f.store.file(QStringLiteral("s2"))->state, FileState::Failed); // Only a running download is reset.
    }

    void theFirstRequestIsDownloadedFirstAndTheLimitIsKept()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("b"), QStringLiteral("B"), QString()));
        QVERIFY(f.store.pinSong(QStringLiteral("a"), QStringLiteral("A"), QString()));
        QVERIFY(f.store.pinSong(QStringLiteral("c"), QStringLiteral("C"), QString()));
        const QList<OfflineFile> two = f.store.filesToDownload(2);
        QCOMPARE(two.size(), 2);
        QCOMPARE(two.at(0).songId, QStringLiteral("b"));
        QCOMPARE(two.at(1).songId, QStringLiteral("a"));
        QVERIFY(f.store.filesToDownload(0).isEmpty());
    }

    void aFileThatHasAnotherPathReportsTheOldPath()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QString replaced = QStringLiteral("unchanged");
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1")), &replaced));
        QVERIFY(replaced.isEmpty());

        // The same path: the new file replaced the old one.
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1")), &replaced));
        QVERIFY(replaced.isEmpty());

        // Another suffix: the old file is not replaced and shall be removed.
        FinishedFile other = finished(QStringLiteral("s1"), QStringLiteral("mp3@192"), QStringLiteral("media/00/00/s1.mp3"));
        QVERIFY(f.store.recordFinished(other, &replaced));
        QCOMPARE(replaced, QStringLiteral("media/00/00/s1.flac"));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->path, QStringLiteral("media/00/00/s1.mp3"));
        QCOMPARE(f.store.knownPaths(), QSet<QString>{QStringLiteral("media/00/00/s1.mp3")});
    }

    void aFinishedFileNeedsARecord()
    {
        Fixture f;
        QVERIFY(!f.store.recordFinished(finished(QStringLiteral("none"))));
        QVERIFY(!f.store.lastError().isEmpty());
    }

    void aSongThatChangedOnTheServerStaysPlayableAndIsDownloadedAgain()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.markChanged(QStringLiteral("s1")));

        const std::optional<OfflineFile> file = f.store.file(QStringLiteral("s1"));
        QCOMPARE(file->remote, RemoteState::Changed);
        QCOMPARE(file->state, FileState::Queued);
        QVERIFY(file->hasFile());
        QVERIFY(f.store.playableFile(QStringLiteral("s1")));
        QCOMPARE(f.store.filesToDownload(10).size(), 1);
        QCOMPARE(f.store.pinById(PinKind::Song, QStringLiteral("s1"))->changedCount, 1);

        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->remote, RemoteState::Current);
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Ready);
        QCOMPARE(f.store.pinById(PinKind::Song, QStringLiteral("s1"))->changedCount, 0);
    }

    void aSongWithoutAFileIsNotMarkedChanged()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.markChanged(QStringLiteral("s1")));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->remote, RemoteState::Current);
        QVERIFY(f.store.markChanged(QStringLiteral("none"))); // A song that has no record is no error.
    }

    void aSongThatIsMissingOnTheServerStaysAndIsNotDownloaded()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("A"), QString(), ids({"s1", "s2"})));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.markMissing(QStringLiteral("s1")));
        QVERIFY(f.store.markMissing(QStringLiteral("s2"))); // Not downloaded yet.

        QCOMPARE(f.store.file(QStringLiteral("s1"))->remote, RemoteState::Missing);
        QVERIFY(f.store.playableFile(QStringLiteral("s1")));
        QVERIFY(f.store.filesToDownload(10).isEmpty()); // The server has no file to give.
        QVERIFY(f.store.filesToRemove().isEmpty());
        QVERIFY(f.store.isNeeded(QStringLiteral("s1")));
        QCOMPARE(f.store.pinById(PinKind::Album, QStringLiteral("a1"))->missingCount, 2);

        // A change of the members of the album does not touch the mark of a song that stays.
        QVERIFY(f.store.setMembers(PinKind::Album, QStringLiteral("a1"), ids({"s1", "s2", "s3"})));
        QCOMPARE(f.store.file(QStringLiteral("s1"))->remote, RemoteState::Missing);

        QVERIFY(f.store.markPresent(QStringLiteral("s2")));
        QCOMPARE(f.store.file(QStringLiteral("s2"))->remote, RemoteState::Current);
        QCOMPARE(sorted(QStringList{f.store.filesToDownload(10).at(0).songId, f.store.filesToDownload(10).at(1).songId}), ids({"s2", "s3"}));
    }

    void aMissingMarkOnlyChangesWithTheUnpin()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.markMissing(QStringLiteral("s1")));
        QVERIFY(f.store.markChanged(QStringLiteral("s1"))); // Missing is not Changed.
        QCOMPARE(f.store.file(QStringLiteral("s1"))->remote, RemoteState::Missing);
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1")))); // Also a new file keeps the mark.
        QCOMPARE(f.store.file(QStringLiteral("s1"))->remote, RemoteState::Missing);
        QVERIFY(f.store.unpin(PinKind::Song, QStringLiteral("s1")));
        QCOMPARE(f.store.filesToRemove().size(), 1);
    }

    void aNewQualityQueuesTheFilesOfAnotherQuality()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("A"), QString(), ids({"s1", "s2", "s3", "s4"})));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"), QStringLiteral("original"))));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s2"), QStringLiteral("mp3@192"))));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s3"), QStringLiteral("original"))));
        QVERIFY(f.store.markMissing(QStringLiteral("s3"))); // The server cannot give a new file.
        // s4 has no file.

        QCOMPARE(f.store.requeueForQuality(QStringLiteral("mp3@192")), 1);
        QCOMPARE(f.store.file(QStringLiteral("s1"))->state, FileState::Queued);
        QVERIFY(f.store.file(QStringLiteral("s1"))->hasFile()); // Still playable.
        QCOMPARE(f.store.file(QStringLiteral("s1"))->quality, QStringLiteral("original"));
        QCOMPARE(f.store.file(QStringLiteral("s2"))->state, FileState::Ready);
        QCOMPARE(f.store.file(QStringLiteral("s3"))->state, FileState::Ready);
        QCOMPARE(f.store.requeueForQuality(QStringLiteral("mp3@192")), 0); // s1 is queued, s2 has the quality, s3 is Missing, s4 has no file.
    }

    void theSummaryOfAPinCountsTheStates()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Album"), QStringLiteral("cov"), ids({"s1", "s2", "s3", "s4", "s5"})));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s1"))));
        QVERIFY(f.store.recordFinished(finished(QStringLiteral("s2"))));
        QVERIFY(f.store.markChanged(QStringLiteral("s2")));
        QVERIFY(f.store.markFailed(QStringLiteral("s3"), OfflineError(OfflineError::Code::Network)));
        QVERIFY(f.store.markMissing(QStringLiteral("s1")));
        QVERIFY(f.store.markDownloading(QStringLiteral("s4")));

        const std::optional<OfflinePin> pin = f.store.pinById(PinKind::Album, QStringLiteral("a1"));
        QVERIFY(pin);
        QCOMPARE(pin->name, QStringLiteral("Album"));
        QCOMPARE(pin->songCount, 5);
        QCOMPARE(pin->playableCount, 2);
        QCOMPARE(pin->pendingCount, 3); // s2 (queued again), s4 (downloading), s5 (queued).
        QCOMPARE(pin->failedCount, 1);
        QCOMPARE(pin->changedCount, 1);
        QCOMPARE(pin->missingCount, 1);
        QCOMPARE(pin->bytes, 2000);
        QVERIFY(!f.store.pinById(PinKind::Album, QStringLiteral("none")));
    }

    void theListOfPinsIsSortedByNameAndAPinWithoutMembersIsListed()
    {
        Fixture f;
        QVERIFY(f.store.pin(PinKind::Playlist, QStringLiteral("p1"), QStringLiteral("beta"), QString(), {}));
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("Alpha"), QString(), ids({"s1"})));
        QVERIFY(f.store.pinSong(QStringLiteral("s9"), QStringLiteral("Gamma"), QString()));
        const QList<OfflinePin> pins = f.store.pins();
        QCOMPARE(pins.size(), 3);
        QCOMPARE(pins.at(0).name, QStringLiteral("Alpha"));
        QCOMPARE(pins.at(1).name, QStringLiteral("beta"));
        QCOMPARE(pins.at(1).songCount, 0);
        QCOMPARE(pins.at(2).name, QStringLiteral("Gamma"));
        QCOMPARE(pins.at(2).kind, PinKind::Song);
    }

    void aLibrarySyncKeepsTheRowsThatAPinNeeds()
    {
        Fixture f;
        const int first = f.library.nextGeneration();
        QVERIFY(f.library.upsertArtists({makeArtist(QStringLiteral("ar1")), makeArtist(QStringLiteral("ar2")), makeArtist(QStringLiteral("ar3")), makeArtist(QStringLiteral("ar4"))}, first));
        QVERIFY(f.library.upsertAlbums({makeAlbum(QStringLiteral("al1"), QStringLiteral("ar1")),
                                        makeAlbum(QStringLiteral("al2"), QStringLiteral("ar2")),
                                        makeAlbum(QStringLiteral("al3"), QStringLiteral("ar3")),
                                        makeAlbum(QStringLiteral("al4"), QStringLiteral("ar4"))},
                                       first));
        QVERIFY(f.library.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("al1"), QStringLiteral("ar1")),
                                       makeSong(QStringLiteral("s2"), QStringLiteral("al2"), QStringLiteral("ar2")),
                                       makeSong(QStringLiteral("s3"), QStringLiteral("al3"), QStringLiteral("ar3")),
                                       makeSong(QStringLiteral("s4"), QStringLiteral("al4"), QStringLiteral("ar4"))},
                                      first));
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString())); // Needs s1, al1, ar1.
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("al2"), QStringLiteral("Two"), QString(), {})); // Needs al2 and ar2 (an empty album).

        // The server lists nothing in the next sync.
        const int second = f.library.nextGeneration();
        QVERIFY(f.library.prune(second));

        QCOMPARE(f.library.songsByIds({QStringLiteral("s1"), QStringLiteral("s2"), QStringLiteral("s3"), QStringLiteral("s4")}).size(), 1);
        QCOMPARE(column(f.library, QStringLiteral("SELECT id FROM album ORDER BY id")), ids({"al1", "al2"}));
        QCOMPARE(column(f.library, QStringLiteral("SELECT id FROM artist ORDER BY id")), ids({"ar1", "ar2"}));

        // After the unpin the next sync removes the rows.
        QVERIFY(f.store.unpin(PinKind::Song, QStringLiteral("s1")));
        QVERIFY(f.store.unpin(PinKind::Album, QStringLiteral("al2")));
        QVERIFY(f.library.prune(f.library.nextGeneration()));
        QVERIFY(column(f.library, QStringLiteral("SELECT id FROM song")).isEmpty());
        QVERIFY(column(f.library, QStringLiteral("SELECT id FROM album")).isEmpty());
        QVERIFY(column(f.library, QStringLiteral("SELECT id FROM artist")).isEmpty());
    }

    void aPrunedSongThatAPinNeedsKeepsItsAlbumAndArtist()
    {
        Fixture f;
        const int first = f.library.nextGeneration();
        QVERIFY(f.library.upsertArtists({makeArtist(QStringLiteral("ar1")), makeArtist(QStringLiteral("ar2"))}, first));
        QVERIFY(f.library.upsertAlbums({makeAlbum(QStringLiteral("al1"), QStringLiteral("ar1"))}, first));
        // The song has the artist ar2 (a guest). Its album has the artist ar1.
        QVERIFY(f.library.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("al1"), QStringLiteral("ar2"))}, first));
        QVERIFY(f.store.pin(PinKind::Playlist, QStringLiteral("p1"), QStringLiteral("List"), QString(), ids({"s1"})));
        QVERIFY(f.library.prune(f.library.nextGeneration()));
        QCOMPARE(column(f.library, QStringLiteral("SELECT id FROM artist ORDER BY id")), ids({"ar1", "ar2"}));
        QCOMPARE(column(f.library, QStringLiteral("SELECT id FROM album")), ids({"al1"}));
    }

    void theCoversOfTheNeededItemsAreListed()
    {
        Fixture f;
        const int first = f.library.nextGeneration();
        QVERIFY(f.library.upsertAlbums({makeAlbum(QStringLiteral("al1"), QStringLiteral("ar1"), QStringLiteral("cov-al1")),
                                        makeAlbum(QStringLiteral("al9"), QStringLiteral("ar1"), QStringLiteral("cov-al9"))},
                                       first));
        QVERIFY(f.library.upsertSongs({makeSong(QStringLiteral("s1"), QStringLiteral("al1"), QStringLiteral("ar1"), QStringLiteral("cov-s1")),
                                       makeSong(QStringLiteral("s2"), QStringLiteral("al1"), QStringLiteral("ar1")), // No cover: the album.
                                       makeSong(QStringLiteral("s3"), QString(), QString()), // No cover and no album: the song.
                                       makeSong(QStringLiteral("s9"), QStringLiteral("al9"), QStringLiteral("ar1"), QStringLiteral("cov-s9"))},
                                      first));
        QVERIFY(f.store.pin(PinKind::Playlist, QStringLiteral("p1"), QStringLiteral("List"), QStringLiteral("cov-p1"), ids({"s1", "s2", "s3"})));
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("al9"), QStringLiteral("Nine"), QString(), {}));
        QCOMPARE(f.store.neededCoverArtIds(), ids({"al1", "cov-al9", "cov-p1", "cov-s1", "s3"}));
    }

    void lyricsAreKeptForANeededSongAndGoWithTheRecord()
    {
        Fixture f;
        QVERIFY(!f.store.setLyrics(QStringLiteral("s1"), std::nullopt, QStringLiteral("server"))); // Not needed.
        QVERIFY(f.store.pin(PinKind::Album, QStringLiteral("a1"), QStringLiteral("A"), QString(), ids({"s1", "s2"})));
        QCOMPARE(f.store.songsWithoutLyrics(), ids({"s1", "s2"}));

        StructuredLyrics lyrics;
        lyrics.synced = true;
        lyrics.language = QStringLiteral("eng");
        lyrics.lines = {{0, QStringLiteral("first line")}, {2500, QStringLiteral("second line with \"quotes\" and ü")}};
        QVERIFY(f.store.setLyrics(QStringLiteral("s1"), lyrics, QStringLiteral("lrclib")));
        QVERIFY(f.store.setLyrics(QStringLiteral("s2"), std::nullopt, QStringLiteral("server")));
        QVERIFY(f.store.songsWithoutLyrics().isEmpty());

        const std::optional<OfflineLyrics> stored = f.store.lyrics(QStringLiteral("s1"));
        QVERIFY(stored);
        QVERIFY(stored->found);
        QCOMPARE(stored->source, QStringLiteral("lrclib"));
        QVERIFY(stored->lyrics.synced);
        QCOMPARE(stored->lyrics.language, QStringLiteral("eng"));
        QCOMPARE(stored->lyrics.lines, lyrics.lines);

        const std::optional<OfflineLyrics> none = f.store.lyrics(QStringLiteral("s2"));
        QVERIFY(none);
        QVERIFY(!none->found);
        QVERIFY(none->lyrics.lines.isEmpty());
        QVERIFY(!f.store.lyrics(QStringLiteral("other")));

        QVERIFY(f.store.setLyrics(QStringLiteral("s1"), std::nullopt, QStringLiteral("server"))); // A later result replaces the old one.
        QVERIFY(!f.store.lyrics(QStringLiteral("s1"))->found);

        QVERIFY(f.store.unpin(PinKind::Album, QStringLiteral("a1")));
        QVERIFY(f.store.removeFile(QStringLiteral("s1")));
        QVERIFY(!f.store.lyrics(QStringLiteral("s1")));
        QVERIFY(f.store.lyrics(QStringLiteral("s2"))); // Not removed yet.
    }

    void aDatabaseOfTheOldSchemaGetsTheTablesAndKeepsItsData()
    {
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("library.sqlite"));
        {
            QSqlDatabase db = QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), QStringLiteral("old-schema"));
            db.setDatabaseName(path);
            QVERIFY(db.open());
            for (const QString &name : {QStringLiteral("0001_initial.sql"), QStringLiteral("0002_genre_nocase_indexes.sql")}) {
                QFile file(QStringLiteral(":/araeplay/library/migrations/") + name);
                QVERIFY(file.open(QIODevice::ReadOnly));
                QString script = QString::fromUtf8(file.readAll());
                script.remove(QRegularExpression(QStringLiteral("^--.*$"), QRegularExpression::MultilineOption));
                for (const QString &statement : script.split(QLatin1Char(';'), Qt::SkipEmptyParts)) {
                    if (!statement.trimmed().isEmpty()) {
                        QSqlQuery query(db);
                        QVERIFY2(query.exec(statement), qPrintable(query.lastError().text()));
                    }
                }
            }
            QSqlQuery query(db);
            QVERIFY(query.exec(QStringLiteral("PRAGMA user_version = 2")));
            QVERIFY(query.exec(QStringLiteral("INSERT INTO song(id, album_id, album_name, artist_id, artist_name, title, sort_key, track_no, disc_no, "
                                              "duration_ms, year, genre, suffix, bitrate, size, path, cover_art_id, starred_at, rating, play_count, seen) "
                                              "VALUES('old-song', 'al', 'Album', 'ar', 'Artist', 'Old title', 'old title', 1, 1, 1000, 2000, 'Rock', "
                                              "'flac', 900, 5000, 'a/b.flac', 'cv', '', 0, 0, 1)")));
            db.close();
        }
        QSqlDatabase::removeDatabase(QStringLiteral("old-schema"));

        {
            LibraryStore library;
            QVERIFY2(library.open(path), qPrintable(library.lastError()));
            const QList<Song> songs = library.songsByIds({QStringLiteral("old-song")});
            QCOMPARE(songs.size(), 1);
            QCOMPARE(songs.first().title, QStringLiteral("Old title"));
            QCOMPARE(songs.first().size, 5000);

            OfflineStore store(library);
            QVERIFY(store.pinSong(QStringLiteral("old-song"), QStringLiteral("Old title"), QStringLiteral("cv")));
            QVERIFY(store.recordFinished(finished(QStringLiteral("old-song"))));
            const int migrationCount = QDir(QStringLiteral(":/araeplay/library/migrations")).entryList({QStringLiteral("*.sql")}, QDir::Files, QDir::Name).size();
            QVERIFY(migrationCount >= 12);
            QCOMPARE(column(library, QStringLiteral("PRAGMA user_version")), QStringList{QString::number(migrationCount)});
        }
        {
            // The data stays after a new start, and a second migration does nothing.
            LibraryStore library;
            QVERIFY2(library.open(path), qPrintable(library.lastError()));
            OfflineStore store(library);
            QVERIFY(store.playableFile(QStringLiteral("old-song")));
            QCOMPARE(store.pins().size(), 1);
            QCOMPARE(library.songsByIds({QStringLiteral("old-song")}).size(), 1);
        }
    }

    void wordLevelLyricsRoundTripAndKeepLegacyTwoElementRows()
    {
        Fixture f;
        QVERIFY(f.store.pinSong(QStringLiteral("s1"), QStringLiteral("One"), QString()));
        QVERIFY(f.store.pinSong(QStringLiteral("s2"), QStringLiteral("Two"), QString()));

        StructuredLyrics lyrics;
        lyrics.synced = true;
        lyrics.language = QStringLiteral("eng");
        lyrics.lines = {
            {1'000, QStringLiteral("Hello world"), {{1'000, 1'400, QStringLiteral("Hello ")}, {1'400, 2'000, QStringLiteral("world")}}},
            {3'000, QStringLiteral("Plain line")},
        };
        QVERIFY(f.store.setLyrics(QStringLiteral("s1"), lyrics, QStringLiteral("server")));

        const std::optional<OfflineLyrics> stored = f.store.lyrics(QStringLiteral("s1"));
        QVERIFY(stored);
        QVERIFY(stored->found);
        QCOMPARE(stored->lyrics.lines, lyrics.lines);

        // Two-element legacy JSON rows still parse cleanly.
        QSqlQuery query(f.library.connection());
        QVERIFY(query.prepare(QStringLiteral("INSERT INTO offline_lyrics(song_id, found, source, synced, language, lines) VALUES('s2', 1, 'server', 1, 'eng', ?)")));
        query.addBindValue(QStringLiteral(R"([[500,"Legacy line"]])"));
        QVERIFY(query.exec());

        const std::optional<OfflineLyrics> legacy = f.store.lyrics(QStringLiteral("s2"));
        QVERIFY(legacy);
        QVERIFY(legacy->found);
        QCOMPARE(legacy->lyrics.lines, (QList<LyricLine>{{500, QStringLiteral("Legacy line")}}));
    }
};

QTEST_GUILESS_MAIN(TestOfflineStore)
#include "tst_offlinestore.moc"
