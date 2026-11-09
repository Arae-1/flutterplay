// SPDX-License-Identifier: GPL-3.0-or-later
// These tests use the fake server and temporary folders only. No test talks to a real server.
#include "core/offline/offlinedownloader.h"
#include "offlinefixture.h"

#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QTest>

using namespace Araeplay;
using namespace Araeplay::OfflineTesting;
using Araeplay::Testing::FakeNavidrome;

namespace
{
constexpr qint64 kPlentyOfSpace = 100LL * 1024 * 1024 * 1024;

QByteArray contentOf(const QString &path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

QStringList partFilesIn(const QString &directory)
{
    QStringList parts;
    QDirIterator iterator(directory, {QStringLiteral("*.part")}, QDir::Files, QDirIterator::Subdirectories);
    while (iterator.hasNext()) {
        parts.append(iterator.next());
    }
    return parts;
}

/// The date that the fake server sends as "Last-Modified" for a song with the default update time.
const QString kDefaultLastModified = QStringLiteral("Thu, 01 Oct 2026 08:00:00 GMT");
} // namespace

class TestOfflineDownloader : public QObject
{
    Q_OBJECT

private:
    /// A downloader for the fixture. The free space is large and the waits before a new try are 0.
    struct Setup {
        explicit Setup(int songs = 3, int albums = 1)
            : f(songs, albums)
            , downloader(&f.transport)
        {
            downloader.setLibrary(&f.library);
            downloader.setClient(f.client.get());
            downloader.setLyricsService(&f.lyrics);
            downloader.setStorage(f.root(), Fixture::profileId());
            downloader.setFreeSpaceFunction([](const QString &) {
                return kPlentyOfSpace;
            });
            downloader.setRetryDelays({0, 0, 0});
        }

        bool runUntilIdle()
        {
            downloader.start();
            return waitFor([this]() {
                return downloader.isIdle();
            });
        }

        QString absolute(const QString &relative) const
        {
            return f.storage().absolutePath(relative);
        }

        Fixture f;
        OfflineDownloader downloader;
    };

private Q_SLOTS:
    void anAlbumIsDownloadedWithItsCoversAndLyrics()
    {
        Setup s(3);
        QVERIFY(s.f.started());
        s.f.server.lyrics.insert(QStringLiteral("s0-0-1"), {true, 0, {{0, QStringLiteral("first")}, {1000, QStringLiteral("second")}}});
        s.f.pinAlbum(Fixture::songIds(3));
        QVERIFY(s.runUntilIdle());

        for (const QString &id : Fixture::songIds(3)) {
            const std::optional<OfflineFile> file = s.f.file(id);
            QVERIFY(file);
            QCOMPARE(file->state, FileState::Ready);
            QCOMPARE(file->remote, RemoteState::Current);
            QCOMPARE(file->quality, QStringLiteral("original"));
            QCOMPARE(file->suffix, QStringLiteral("flac"));
            QCOMPARE(file->server.size, qint64(30'000'000));
            QCOMPARE(file->server.marker, QString::fromLatin1(FakeNavidrome::kDefaultUpdatedAt));
            QCOMPARE(file->contentType, QStringLiteral("audio/flac"));
            const QByteArray expected = s.f.server.fileOf(id);
            QCOMPARE(file->size, qint64(expected.size()));
            QCOMPARE(contentOf(s.absolute(file->path)), expected);
        }
        QVERIFY(partFilesIn(s.f.root()).isEmpty());

        // The original file comes with the format "raw".
        QCOMPARE(s.f.server.streamCalls.size(), 3);
        for (const auto &call : s.f.server.streamCalls) {
            QCOMPARE(call.format, QStringLiteral("raw"));
            QCOMPARE(call.maxBitRate, 0);
            QVERIFY(call.range.isEmpty());
            QCOMPARE(call.status, 200);
        }

        // One cover for each song cover id and for the pin.
        const QStringList coverIds = s.f.offline<QStringList>([](OfflineStore &store) {
            return store.neededCoverArtIds();
        });
        QCOMPARE(coverIds.size(), 4);
        for (const QString &id : coverIds) {
            const QByteArray cover = contentOf(s.absolute(OfflineStorage::relativeCoverPath(id)));
            QVERIFY2(cover.startsWith("\x89PNG"), qPrintable(id));
        }

        // Lyrics: the found set, and "none" for the others.
        const auto lyrics = s.f.offline<std::optional<OfflineLyrics>>([](OfflineStore &store) {
            return store.lyrics(QStringLiteral("s0-0-1"));
        });
        QVERIFY(lyrics && lyrics->found);
        QCOMPARE(lyrics->source, QStringLiteral("server"));
        QCOMPARE(lyrics->lyrics.lines.size(), 2);
        const auto none = s.f.offline<std::optional<OfflineLyrics>>([](OfflineStore &store) {
            return store.lyrics(QStringLiteral("s0-0-0"));
        });
        QVERIFY(none && !none->found);
        QVERIFY(s.f.offline<QStringList>([](OfflineStore &store) {
                        return store.songsWithoutLyrics();
                    })
                    .isEmpty());

        const OfflineDownloader::Overview overview = s.downloader.overview();
        QCOMPARE(overview.ready, 3);
        QCOMPARE(overview.queued + overview.downloading + overview.failed, 0);
        QVERIFY(overview.readyBytes > 0);
    }

    void aTranscodeIsStoredWithTheBytesThatArrived()
    {
        Setup s(1);
        s.downloader.setQuality(*OfflineQuality::transcoded(64, QStringLiteral("opus")));
        s.f.pinAlbum(Fixture::songIds(1));
        QVERIFY(s.runUntilIdle());

        const OfflineFile file = *s.f.file(QStringLiteral("s0-0-0"));
        QCOMPARE(file.state, FileState::Ready);
        QCOMPARE(file.quality, QStringLiteral("opus@64"));
        QCOMPARE(file.suffix, QStringLiteral("opus"));
        QVERIFY(file.path.endsWith(QLatin1String(".opus")));
        const QByteArray expected = FakeNavidrome::transcodeOf(s.f.server.fileOf(QStringLiteral("s0-0-0")), 64);
        QCOMPARE(contentOf(s.absolute(file.path)), expected);
        QCOMPARE(file.size, qint64(expected.size()));
        // The server is asked for the format and the bit rate, and not for an estimate of the length.
        const auto call = s.f.server.streamCalls.first();
        QCOMPARE(call.maxBitRate, 64);
        QCOMPARE(call.format, QStringLiteral("opus"));
        QVERIFY(!call.estimateContentLength);
    }

    void aRawTransferThatStoppedGoesOnWithTheRangeAfterTheStop()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.f.server.streamCuts.insert(id, {5000, true});
        s.f.pinAlbum(Fixture::songIds(1));
        QVERIFY(s.runUntilIdle());

        QCOMPARE(s.f.file(id)->state, FileState::Ready);
        QCOMPARE(contentOf(s.absolute(s.f.file(id)->path)), s.f.server.fileOf(id));
        QCOMPARE(s.f.server.streamCalls.size(), 2);
        QCOMPARE(s.f.server.streamCalls.at(0).status, 200);
        QVERIFY(s.f.server.streamCalls.at(0).range.isEmpty());
        QVERIFY(s.f.server.streamCalls.at(1).range.startsWith(QLatin1String("bytes=")));
        QCOMPARE(s.f.server.streamCalls.at(1).ifRange, kDefaultLastModified);
        QCOMPARE(s.f.server.streamCalls.at(1).status, 206);
    }

    void aPartFileOfAStopGoesOnAtTheNextStart()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.f.pinAlbum(Fixture::songIds(1));
        const QByteArray whole = s.f.server.fileOf(id);
        const qint64 half = whole.size() / 2;
        // The stop left the first half. The record has the state Downloading and the validator of the part.
        const QString relative = OfflineStorage::relativeSongPath(id, QStringLiteral("flac"));
        const QString part = OfflineStorage::partPath(s.absolute(relative));
        QVERIFY(QDir().mkpath(QFileInfo(part).absolutePath()));
        QFile file(part);
        QVERIFY(file.open(QIODevice::WriteOnly));
        file.write(whole.left(half));
        file.close();
        QVERIFY(s.f.offline<bool>([&](OfflineStore &store) {
            return store.markDownloading(id) && store.setPartValidator(id, kDefaultLastModified);
        }));

        QVERIFY(s.runUntilIdle());
        QCOMPARE(contentOf(s.absolute(s.f.file(id)->path)), whole);
        QCOMPARE(s.f.server.streamCalls.size(), 1);
        QCOMPARE(s.f.server.streamCalls.first().range, QStringLiteral("bytes=%1-").arg(half));
        QCOMPARE(s.f.server.streamCalls.first().status, 206);
    }

    void aPartFileOfAnOtherVersionStartsAgain()
    {
        for (const bool serverFileChanged : {true, false}) {
            Setup s(1);
            const QString id = QStringLiteral("s0-0-0");
            s.f.pinAlbum(Fixture::songIds(1));
            const QByteArray whole = s.f.server.fileOf(id);
            // The part is wrong: it has other bytes. The server says that, with a date that does not match, or with a range that is too far.
            const QString relative = OfflineStorage::relativeSongPath(id, QStringLiteral("flac"));
            const QString part = OfflineStorage::partPath(s.absolute(relative));
            QVERIFY(QDir().mkpath(QFileInfo(part).absolutePath()));
            QFile file(part);
            QVERIFY(file.open(QIODevice::WriteOnly));
            file.write(serverFileChanged ? QByteArray(whole.size() / 2, 'x') : QByteArray(whole.size() + 10, 'x'));
            file.close();
            const QString validator = serverFileChanged ? QStringLiteral("Wed, 01 Jan 2025 00:00:00 GMT") : kDefaultLastModified;
            QVERIFY(s.f.offline<bool>([&](OfflineStore &store) {
                return store.markDownloading(id) && store.setPartValidator(id, validator);
            }));

            QVERIFY(s.runUntilIdle());
            QCOMPARE(contentOf(s.absolute(s.f.file(id)->path)), whole);
            if (serverFileChanged) {
                // "If-Range" does not match, so the server sends the whole file with the status 200.
                QCOMPARE(s.f.server.streamCalls.size(), 1);
                QCOMPARE(s.f.server.streamCalls.first().status, 200);
            } else {
                // The range is not satisfiable (416). The downloader starts again without a range.
                QCOMPARE(s.f.server.streamCalls.size(), 2);
                QCOMPARE(s.f.server.streamCalls.at(0).status, 416);
                QVERIFY(s.f.server.streamCalls.at(1).range.isEmpty());
            }
        }
    }

    void aTranscodeThatStoppedStartsAgainAtZero()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.downloader.setQuality(*OfflineQuality::transcoded(128, QStringLiteral("mp3")));
        s.f.server.streamCuts.insert(id, {1500, true});
        s.f.pinAlbum(Fixture::songIds(1));
        QVERIFY(s.runUntilIdle());

        QCOMPARE(s.f.file(id)->state, FileState::Ready);
        QCOMPARE(contentOf(s.absolute(s.f.file(id)->path)), FakeNavidrome::transcodeOf(s.f.server.fileOf(id), 128));
        QCOMPARE(s.f.server.streamCalls.size(), 2);
        for (const auto &call : s.f.server.streamCalls) {
            QVERIFY(call.range.isEmpty());
            QVERIFY(call.ifRange.isEmpty());
        }
    }

    void aTruncatedTranscodeIsNeverReady()
    {
        for (const bool unsized : {true, false}) {
            Setup s(1);
            const QString id = QStringLiteral("s0-0-0");
            s.downloader.setQuality(*OfflineQuality::transcoded(128, QStringLiteral("mp3")));
            // With "transcodeSeekable" the answer has a length. Without it the answer is chunked and has no end chunk.
            s.f.server.transcodeSeekable = !unsized;
            s.f.server.streamCuts.insert(id, {1500, false});
            s.f.pinAlbum(Fixture::songIds(1));
            QVERIFY(s.runUntilIdle());

            const OfflineFile file = *s.f.file(id);
            QCOMPARE(file.state, FileState::Failed);
            QVERIFY(!file.hasFile());
            QCOMPARE(file.error.code(), OfflineError::Code::Network);
            QCOMPARE(s.f.server.streamCalls.size(), int(OfflineDownloader::kMaxAttempts));
            QVERIFY(partFilesIn(s.f.root()).isEmpty());
            QVERIFY(s.f.offline<QStringList>([](OfflineStore &store) {
                            return store.playableSongIds();
                        })
                        .isEmpty());
        }
    }

    void anErrorBodyIsNotStored()
    {
        Setup s(2);
        s.f.server.errorBodySongs.insert(QStringLiteral("s0-0-0"));
        s.f.pinAlbum(Fixture::songIds(2));
        QVERIFY(s.runUntilIdle());

        const OfflineFile bad = *s.f.file(QStringLiteral("s0-0-0"));
        QCOMPARE(bad.state, FileState::Failed);
        QCOMPARE(bad.error.code(), OfflineError::Code::ServerError);
        QVERIFY(!bad.hasFile());
        // The other song is not affected.
        QCOMPARE(s.f.file(QStringLiteral("s0-0-1"))->state, FileState::Ready);
        // Only the file of the good song and the covers are on the disk.
        QDirIterator iterator(s.f.root() + QStringLiteral("/profile-1/media"), QDir::Files, QDirIterator::Subdirectories);
        int mediaFiles = 0;
        while (iterator.hasNext()) {
            iterator.next();
            ++mediaFiles;
        }
        QCOMPARE(mediaFiles, 1);
    }

    void aFileThatIsTooSmallIsRefused()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.f.server.songFiles.insert(id, QByteArray(100, 'a'));
        s.f.pinAlbum(Fixture::songIds(1));
        QVERIFY(s.runUntilIdle());

        const OfflineFile file = *s.f.file(id);
        QCOMPARE(file.state, FileState::Failed);
        QCOMPARE(file.error.code(), OfflineError::Code::TooSmall);
        QVERIFY(!file.hasFile());
    }

    void aServerErrorGetsNewTriesAndThenSucceeds()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.f.server.failNextStreams = 2;
        s.f.pinAlbum(Fixture::songIds(1));
        QVERIFY(s.runUntilIdle());
        QCOMPARE(s.f.file(id)->state, FileState::Ready);
        QCOMPARE(s.f.server.streamCalls.size(), 3);
        QCOMPARE(s.f.server.streamCalls.at(0).status, 500);
        QCOMPARE(s.f.server.streamCalls.at(2).status, 200);
    }

    void theWaitsBeforeNewTriesFollowTheClock()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        qint64 now = 1'000'000;
        s.downloader.setClock([&now]() {
            return now;
        });
        s.downloader.setRetryDelays({5000, 15000, 60000});
        s.f.server.failingSongs.insert(id);
        s.f.pinAlbum(Fixture::songIds(1));
        s.downloader.start();

        const auto waitsFor = [&](int calls, qint64 retryAt) {
            QVERIFY(waitFor([&]() {
                const auto progress = s.downloader.progressOf(id);
                return s.f.server.streamCalls.size() == calls && progress && progress->state == OfflineDownloader::TransferState::WaitingForRetry;
            }));
            QCOMPARE(s.downloader.progressOf(id)->retryAt, retryAt);
            QCOMPARE(s.downloader.progressOf(id)->attempt, calls + 1);
            QCOMPARE(s.downloader.progressOf(id)->error, OfflineError(OfflineError::Code::HttpError, 500));
            // The state in the database is Queued, so a restart takes the file again.
            QCOMPARE(s.f.file(id)->state, FileState::Queued);
        };
        waitsFor(1, now + 5000);

        // No time has passed: no new try.
        s.downloader.processRetries();
        QTest::qWait(100);
        QCOMPARE(s.f.server.streamCalls.size(), 1);

        now += 4999;
        s.downloader.processRetries();
        QTest::qWait(100);
        QCOMPARE(s.f.server.streamCalls.size(), 1);

        now += 1;
        s.downloader.processRetries();
        waitsFor(2, now + 15000);
        now += 15000;
        s.downloader.processRetries();
        waitsFor(3, now + 60000);
        now += 60000;
        s.downloader.processRetries();

        QVERIFY(waitFor([&]() {
            return s.f.file(id)->state == FileState::Failed;
        }));
        QCOMPARE(s.f.server.streamCalls.size(), 4);
        QCOMPARE(s.f.file(id)->error, OfflineError(OfflineError::Code::HttpError, 500));
        QVERIFY(!s.downloader.progressOf(id));

        // A manual retry gives new tries.
        s.f.server.failingSongs.clear();
        s.downloader.retryFailed();
        QVERIFY(waitFor([&]() {
            return s.f.file(id)->state == FileState::Ready;
        }));
    }

    void theStoredErrorIsACodeWithoutAddressAndToken()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.f.server.failingSongs.insert(id);
        s.f.pinAlbum(Fixture::songIds(1));
        QVERIFY(s.runUntilIdle());
        const QString stored = s.f.offline<QString>([id](OfflineStore &store) {
            return store.file(id)->error.key();
        });
        QCOMPARE(stored, QStringLiteral("http-error:500"));
        QVERIFY(!stored.contains(QLatin1String("127.0.0.1")));
        QVERIFY(!stored.contains(s.f.server.password));
    }

    void aFullDiskStopsAllDownloadsUntilTheUserResumes()
    {
        Setup s(3);
        qint64 freeBytes = 10 * 1024 * 1024; // Less than the margin.
        s.downloader.setFreeSpaceFunction([&freeBytes](const QString &) {
            return freeBytes;
        });
        s.f.pinAlbum(Fixture::songIds(3));
        QSignalSpy problem(&s.downloader, &OfflineDownloader::storageProblem);
        s.downloader.start();
        QVERIFY(waitFor([&]() {
            return s.downloader.stopReason() == OfflineDownloader::StopReason::DiskFull;
        }));
        QCOMPARE(problem.size(), 1);
        QCOMPARE(problem.first().first().value<OfflineDownloader::StopReason>(), OfflineDownloader::StopReason::DiskFull);
        QVERIFY(!s.downloader.isRunning());
        QVERIFY(waitFor([&]() {
            return s.downloader.activeFiles().isEmpty();
        }));
        QTest::qWait(100);
        QCOMPARE(s.f.server.streamCalls.size(), 0);
        for (const QString &id : Fixture::songIds(3)) {
            QCOMPARE(s.f.file(id)->state, FileState::Queued);
        }

        freeBytes = kPlentyOfSpace;
        s.downloader.resume();
        QVERIFY(waitFor([&]() {
            return s.downloader.isIdle();
        }));
        QCOMPARE(s.downloader.overview().ready, 3);
    }

    void theNumberOfParallelDownloadsHasALimit()
    {
        {
            Setup s(1);
            QCOMPARE(s.downloader.parallelDownloads(), int(OfflineDownloader::kDefaultParallelDownloads));
            s.downloader.setParallelDownloads(10);
            QCOMPARE(s.downloader.parallelDownloads(), int(OfflineDownloader::kMaxParallelDownloads));
            s.downloader.setParallelDownloads(0);
            QCOMPARE(s.downloader.parallelDownloads(), 1);
        }
        for (const int limit : {2, 3}) {
            Setup s(8);
            s.f.server.latencyMs = 40;
            s.f.pinAlbum(Fixture::songIds(8));
            s.downloader.setParallelDownloads(limit);
            int highest = 0;
            const auto check = [&]() {
                int active = 0;
                for (const auto &progress : s.downloader.activeFiles()) {
                    active += progress.state != OfflineDownloader::TransferState::WaitingForRetry ? 1 : 0;
                }
                highest = std::max(highest, active);
            };
            connect(&s.downloader, &OfflineDownloader::fileStateChanged, this, check);
            connect(&s.downloader, &OfflineDownloader::progressChanged, this, check);
            QVERIFY(s.runUntilIdle());
            QVERIFY(highest <= limit);
            QVERIFY(highest >= 1);
            QCOMPARE(s.downloader.overview().ready, 8);
        }
    }

    void pausingAndAnOfflineModeStopTheNetworkAndKeepTheQueue()
    {
        for (const bool offlineMode : {false, true}) {
            Setup s(6);
            s.f.server.latencyMs = 60;
            s.f.pinAlbum(Fixture::songIds(6));
            s.downloader.start();
            QVERIFY(waitFor([&]() {
                return !s.downloader.activeFiles().isEmpty();
            }));
            if (offlineMode) {
                s.downloader.setAllowed(false);
                QCOMPARE(s.downloader.stopReason(), OfflineDownloader::StopReason::NotAllowed);
            } else {
                s.downloader.pause();
                QCOMPARE(s.downloader.stopReason(), OfflineDownloader::StopReason::UserPaused);
            }
            QVERIFY(s.downloader.activeFiles().isEmpty());
            QVERIFY(!s.downloader.isRunning());
            QTest::qWait(300);
            const int calls = s.f.server.streamCalls.size();
            QTest::qWait(300);
            QCOMPARE(s.f.server.streamCalls.size(), calls);
            // The files that did not finish are in the queue. No file is Downloading.
            QVERIFY(waitFor([&]() {
                return s.f.offline<OfflineFileCounts>([](OfflineStore &store) {
                           return store.fileCounts();
                       }).downloading
                    == 0;
            }));

            if (offlineMode) {
                s.downloader.setAllowed(true);
            } else {
                s.downloader.resume();
            }
            QVERIFY(waitFor([&]() {
                return s.downloader.isIdle();
            }));
            QCOMPARE(s.downloader.overview().ready, 6);
        }
    }

    void aFileThatIsCancelledHasTheStateFailed()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.downloader.setRetryDelays({60000, 60000, 60000});
        s.f.server.failingSongs.insert(id);
        s.f.pinAlbum(Fixture::songIds(1));
        s.downloader.start();
        QVERIFY(waitFor([&]() {
            const auto progress = s.downloader.progressOf(id);
            return progress && progress->state == OfflineDownloader::TransferState::WaitingForRetry;
        }));
        QVERIFY(!s.downloader.cancel(QStringLiteral("unknown")));
        QVERIFY(s.downloader.cancel(id));
        QVERIFY(waitFor([&]() {
            return s.f.file(id)->state == FileState::Failed;
        }));
        QCOMPARE(s.f.file(id)->error.code(), OfflineError::Code::Cancelled);
        QVERIFY(!s.downloader.progressOf(id));
    }

    void filesOfSongsThatNoPinNeedsAreRemovedWithTheirCovers()
    {
        Setup s(3);
        s.f.pinAlbum(Fixture::songIds(3));
        QVERIFY(s.runUntilIdle());
        const QString kept = QStringLiteral("s0-0-0");
        const QString removed = QStringLiteral("s0-0-1");
        const QString removedPath = s.absolute(s.f.file(removed)->path);
        const QString removedCover = s.absolute(OfflineStorage::relativeCoverPath(QStringLiteral("mf-") + removed));
        QVERIFY(QFileInfo::exists(removedPath));
        QVERIFY(QFileInfo::exists(removedCover));

        QVERIFY(s.f.offline<bool>([&](OfflineStore &store) {
            return store.setMembers(PinKind::Album, QStringLiteral("al0-0"), {kept, QStringLiteral("s0-0-2")});
        }));
        s.downloader.collectGarbage();
        QVERIFY(waitFor([&]() {
            return s.downloader.isIdle() && !QFileInfo::exists(removedCover);
        }));
        QVERIFY(!QFileInfo::exists(removedPath));
        QVERIFY(!s.f.file(removed));
        QVERIFY(QFileInfo::exists(s.absolute(s.f.file(kept)->path)));
        QVERIFY(QFileInfo::exists(s.absolute(OfflineStorage::relativeCoverPath(QStringLiteral("mf-") + kept))));
        QCOMPARE(s.downloader.overview().ready, 2);
    }

    void theStartRemovesFilesThatNoRecordNamesAndKeepsTheUsefulPart()
    {
        Setup s(2);
        s.f.pinAlbum(Fixture::songIds(2));
        const QString strayMedia = s.absolute(OfflineStorage::relativeSongPath(QStringLiteral("stray"), QStringLiteral("mp3")));
        const QString strayPart = OfflineStorage::partPath(s.absolute(OfflineStorage::relativeSongPath(QStringLiteral("stray"), QStringLiteral("mp3"))));
        QVERIFY(QDir().mkpath(QFileInfo(strayMedia).absolutePath()));
        QVERIFY(QDir().mkpath(QFileInfo(strayPart).absolutePath()));
        for (const QString &path : {strayMedia, strayPart}) {
            QFile file(path);
            QVERIFY(file.open(QIODevice::WriteOnly));
            file.write("abc");
        }
        QVERIFY(s.runUntilIdle());
        QVERIFY(!QFileInfo::exists(strayMedia));
        QVERIFY(!QFileInfo::exists(strayPart));
        QCOMPARE(s.downloader.overview().ready, 2);
    }

    void aChangedSongIsReplacedAndTheOldFileGoes()
    {
        Setup s(1);
        const QString id = QStringLiteral("s0-0-0");
        s.f.pinAlbum(Fixture::songIds(1));
        QVERIFY(s.runUntilIdle());
        const OfflineFile before = *s.f.file(id);
        const QString oldPath = s.absolute(before.path);
        QVERIFY(before.path.endsWith(QLatin1String(".flac")));

        // The server has a new file with another suffix. The library cache has the new data.
        s.f.server.songSuffixes.insert(id, QStringLiteral("mp3"));
        s.f.server.songFiles.insert(id, QByteArray(5000, 'n'));
        s.f.server.songUpdatedAt.insert(id, QStringLiteral("2026-11-01T00:00:00Z"));
        const Song changed = s.f.songOf(id);
        QVERIFY(s.f.read<bool>([changed](LibraryStore &store) {
            return store.upsertSongs({changed}, 2);
        }));
        QVERIFY(s.f.offline<bool>([&](OfflineStore &store) {
            return store.markChanged(id);
        }));
        QCOMPARE(s.f.file(id)->remote, RemoteState::Changed);
        QVERIFY(QFileInfo::exists(oldPath)); // The old file stays playable.
        QVERIFY(s.f.offline<bool>([&](OfflineStore &store) {
            return store.playableFile(id).has_value();
        }));

        s.downloader.kick();
        QVERIFY(waitFor([&]() {
            return s.downloader.isIdle() && s.f.file(id)->state == FileState::Ready;
        }));
        const OfflineFile after = *s.f.file(id);
        QCOMPARE(after.remote, RemoteState::Current);
        QVERIFY(after.path.endsWith(QLatin1String(".mp3")));
        QCOMPARE(contentOf(s.absolute(after.path)), QByteArray(5000, 'n'));
        QCOMPARE(after.server.suffix, QStringLiteral("mp3"));
        QCOMPARE(after.server.marker, QStringLiteral("2026-11-01T00:00:00Z"));
        QVERIFY(!QFileInfo::exists(oldPath));
    }

    void aCoverThatTheServerRefusesIsNotStored()
    {
        Setup s(1);
        Song song = s.f.songOf(QStringLiteral("s0-0-0"));
        song.coverArtId = QStringLiteral("none-1"); // The fake server answers an error document with the status 200.
        QVERIFY(s.f.read<bool>([song](LibraryStore &store) {
            return store.upsertSongs({song}, 1);
        }));
        QVERIFY(s.f.offline<bool>([](OfflineStore &store) {
            return store.pin(PinKind::Song, QStringLiteral("s0-0-0"), QStringLiteral("One"), QString(), {QStringLiteral("s0-0-0")});
        }));
        QVERIFY(s.runUntilIdle());
        QCOMPARE(s.f.file(QStringLiteral("s0-0-0"))->state, FileState::Ready);
        QVERIFY(!QFileInfo::exists(s.absolute(OfflineStorage::relativeCoverPath(QStringLiteral("none-1")))));
    }

    void withoutAFolderNothingIsDownloaded()
    {
        Setup s(1);
        s.downloader.setStorage(QString(), Fixture::profileId());
        s.f.pinAlbum(Fixture::songIds(1));
        s.downloader.start();
        QTest::qWait(200);
        QCOMPARE(s.downloader.stopReason(), OfflineDownloader::StopReason::NoStorage);
        QCOMPARE(s.f.server.streamCalls.size(), 0);
        QCOMPARE(s.f.server.hits(QStringLiteral("/rest/getCoverArt")), 0);
        s.downloader.setStorage(s.f.root(), Fixture::profileId());
        QVERIFY(waitFor([&]() {
            return s.downloader.isIdle();
        }));
        QCOMPARE(s.downloader.overview().ready, 1);
    }

    void theOverviewAndTheSignalsFollowTheWork()
    {
        Setup s(2);
        s.f.pinAlbum(Fixture::songIds(2));
        QSignalSpy overviewSpy(&s.downloader, &OfflineDownloader::overviewChanged);
        QSignalSpy stateSpy(&s.downloader, &OfflineDownloader::fileStateChanged);
        QSignalSpy idleSpy(&s.downloader, &OfflineDownloader::idle);
        QVERIFY(s.runUntilIdle());
        QVERIFY(overviewSpy.size() >= 1);
        QVERIFY(stateSpy.size() >= 4);
        QVERIFY(idleSpy.size() >= 1);
        QCOMPARE(s.downloader.overview().ready, 2);
        QCOMPARE(s.downloader.overview().activeBytesDone, 0);
        QVERIFY(s.downloader.activeFiles().isEmpty());
    }
};

QTEST_MAIN(TestOfflineDownloader)
#include "tst_offlinedownloader.moc"
