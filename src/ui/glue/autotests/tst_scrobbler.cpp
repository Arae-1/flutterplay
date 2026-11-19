// SPDX-License-Identifier: GPL-3.0-or-later
// The tests play real audio files on the null output with the fake server. The clock of the play time is a fake clock
// that the test moves, so that a song of 200 seconds counts in a moment. No test talks to a real server.
#include "core/library/playhistorystore.h"
#include "core/player/clicktrack.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/playback.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QElapsedTimer>
#include <QFile>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <algorithm>

#include <clocale>

using namespace Araeplay;
using namespace Araeplay::Testing;

class TestScrobbler : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;
    /// The songs of the fake server are 200 seconds long. A play counts after 100 seconds.
    static constexpr qint64 halfMs = 100'000;
    static constexpr qint64 baseEpoch = 1'700'000'000'000;

    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    QTemporaryDir m_audio;
    MemoryCredentialStore m_credentials;
    QByteArray m_wav;

    /// The clock of the tests. The time stands still until a test moves it.
    struct FakeClock {
        qint64 monotonic = 1000;
        qint64 epoch = baseEpoch;
        void advance(qint64 ms)
        {
            monotonic += ms;
            epoch += ms;
        }
    };

    struct Fixture {
        Fixture(TestScrobbler *test, FakeNavidrome &server, FakeClock *clock)
            : session(test->m_data.path(), test->m_cache.path(), &test->m_credentials)
            , playback(&session)
        {
            server.streamData = test->m_wav;
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QString error;
            if (!playback.initialize(options, &error)) {
                qFatal("%s", qPrintable(error));
            }
            scrobbler = std::make_unique<Scrobbler>(&session,
                                                    &playback,
                                                    PlayTracker::Clock{[clock]() {
                                                                           return clock->monotonic;
                                                                       },
                                                                       [clock]() {
                                                                           return clock->epoch;
                                                                       }});
            session.start();
        }

        void connectToServer(FakeNavidrome &server)
        {
            session.connectToServer(QString(), server.url().toString(), server.user, server.password);
            session.confirmPlainHttp();
            QTRY_COMPARE_WITH_TIMEOUT(session.state(), Session::Ready, waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(!session.isSyncing(), 30'000);
        }

        Session session;
        Playback playback;
        std::unique_ptr<Scrobbler> scrobbler;
    };

    /// The song of the fake server with its length from the server.
    static Song song(int index)
    {
        Song result;
        result.id = QStringLiteral("s0-0-%1").arg(index);
        result.title = result.id;
        result.albumId = QStringLiteral("al0-0");
        result.durationMs = 200'000;
        return result;
    }

    static QList<Song> songs(int count)
    {
        QList<Song> result;
        for (int i = 0; i < count; ++i) {
            result.append(song(i));
        }
        return result;
    }

    static QList<FakeNavidrome::ScrobbleCall> submissions(const FakeNavidrome &server)
    {
        QList<FakeNavidrome::ScrobbleCall> result;
        for (const auto &call : server.scrobbles) {
            if (call.submission) {
                result.append(call);
            }
        }
        return result;
    }

    static QList<FakeNavidrome::ScrobbleCall> nowPlaying(const FakeNavidrome &server)
    {
        QList<FakeNavidrome::ScrobbleCall> result;
        for (const auto &call : server.scrobbles) {
            if (!call.submission) {
                result.append(call);
            }
        }
        return result;
    }

    /// The play count of a song in the library cache.
    static qint64 cachedPlayCount(Session &session, const QString &songId)
    {
        qint64 count = -1;
        bool done = false;
        session.library()->run<QVariantList>(
            [](LibraryStore &store) {
                LibraryQuery query;
                query.entity = LibraryEntity::Song;
                return store.fetch(query, 0, 1000);
            },
            &session,
            [&](QVariantList rows) {
                for (const QVariant &row : rows) {
                    if (row.value<Song>().id == songId) {
                        count = row.value<Song>().playCount;
                    }
                }
                done = true;
            });
        static_cast<void>(QTest::qWaitFor([&done]() { return done; }, waitMs));
        return count;
    }

    /// The plays of the history of the library cache, the oldest first.
    static QList<PlayHistoryEntry> history(Session &session)
    {
        QList<PlayHistoryEntry> entries;
        bool done = false;
        session.library()->run<QList<PlayHistoryEntry>>(
            [](LibraryStore &store) {
                return PlayHistoryStore(store).entries(SortSpec{SortField::Time, false});
            },
            &session,
            [&](QList<PlayHistoryEntry> result) {
                entries = result;
                done = true;
            });
        static_cast<void>(QTest::qWaitFor([&done]() { return done; }, waitMs));
        return entries;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
        QVERIFY(m_audio.isValid());
        // Short files: a song ends after 4 seconds of real time, and the queue goes on without a gap.
        const QString path = m_audio.filePath(QStringLiteral("click.wav"));
        QVERIFY(writeClickTrack(path, 4));
        QFile file(path);
        QVERIFY(file.open(QIODevice::ReadOnly));
        m_wav = file.readAll();
    }

    void init()
    {
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        m_credentials.passwords.clear();
    }

    void theSettingsStartOnAndPublicAndAreRemembered()
    {
        FakeNavidrome server(1, 1, 1);
        FakeClock clock;
        QTemporaryDir config;
        QVERIFY(config.isValid());
        const QString file = config.filePath(QStringLiteral("rc"));
        {
            Fixture f(this, server, &clock);
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            settings.bindScrobbler(f.scrobbler.get());
            QVERIFY(f.scrobbler->isEnabled());
            QVERIFY(!f.scrobbler->isPrivateMode());
            f.scrobbler->setPrivateMode(true);
            f.scrobbler->setEnabled(false);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        Fixture f(this, server, &clock);
        AppSettings settings(second);
        settings.bindScrobbler(f.scrobbler.get());
        QVERIFY(!f.scrobbler->isEnabled());
        QVERIFY(f.scrobbler->isPrivateMode());
        QVERIFY(!f.scrobbler->isRecording());
        f.scrobbler->setEnabled(true);
        QVERIFY(!f.scrobbler->isRecording()); // The private mode is still on.
        f.scrobbler->setPrivateMode(false);
        QVERIFY(f.scrobbler->isRecording());
    }

    void nowPlayingGoesOutWhenTheSongStartsWithTheTimeOfTheStart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(2)));
        QTRY_COMPARE_WITH_TIMEOUT(server.scrobbles.size(), 1, waitMs);
        QCOMPARE(server.scrobbles.first().songId, QStringLiteral("s0-0-2"));
        QVERIFY(!server.scrobbles.first().submission);
        QCOMPARE(server.scrobbles.first().playedAtMs, baseEpoch);
        QVERIFY(submissions(server).isEmpty());
    }

    void theSubmissionComesAtHalfTheSongAndRaisesThePlayCount()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        const qint64 before = cachedPlayCount(f.session, QStringLiteral("s0-0-2"));

        f.playback.playSong(QVariant::fromValue(song(2)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(halfMs - 1);
        QTest::qWait(1300); // Longer than the check of the tracker.
        QVERIFY(submissions(server).isEmpty());
        clock.advance(1);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        // The submission has the id and the time of the start of the play.
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-2"));
        QCOMPARE(submissions(server).first().playedAtMs, baseEpoch);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->pendingCount(), 0, waitMs);
        // The cache has the play, so the weighted shuffle sees it.
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlayCount(f.session, QStringLiteral("s0-0-2")), before + 1, waitMs);
    }

    void aCountedPlayIsInTheHistoryWithTheFieldsOfTheSongAndTheTimeOfTheStart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        QVERIFY(history(f.session).isEmpty());

        f.playback.playSong(QVariant::fromValue(song(2)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        // The play has not counted yet: nothing is in the history.
        clock.advance(halfMs - 1);
        QTest::qWait(1300);
        QVERIFY(history(f.session).isEmpty());
        clock.advance(1);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history(f.session).size(), 1, waitMs);
        const PlayHistoryEntry entry = history(f.session).first();
        // The call to the server and the history have the same song and the same time.
        QCOMPARE(entry.song.id, QStringLiteral("s0-0-2"));
        QCOMPARE(entry.playedAtMs, submissions(server).first().playedAtMs);
        QCOMPARE(entry.playedAtMs, baseEpoch);
        QCOMPARE(entry.song.title, song(2).title);
        QCOMPARE(entry.song.artistName, song(2).artistName);
        QCOMPARE(entry.song.albumName, song(2).albumName);
        QCOMPARE(entry.song.durationMs, song(2).durationMs);
        // The play counts one time.
        QTest::qWait(1500);
        QCOMPARE(history(f.session).size(), 1);
    }

    void aPlayThatDoesNotCountLeavesNoEntry()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        // A stop before the half of the song, and then the next song that counts.
        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(halfMs / 2);
        QTest::qWait(1300);
        f.playback.playSong(QVariant::fromValue(song(1)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history(f.session).size(), 1, waitMs);
        QCOMPARE(history(f.session).first().song.id, QStringLiteral("s0-0-1"));
    }

    void aRepeatMakesAnEntryForEachPlay()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(0)));
        f.playback.queue()->setRepeat(PlayQueueModel::RepeatOne);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 2, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history(f.session).size(), 2, waitMs);
        const QList<PlayHistoryEntry> entries = history(f.session);
        QCOMPARE(entries.at(0).song.id, QStringLiteral("s0-0-0"));
        QCOMPARE(entries.at(1).song.id, QStringLiteral("s0-0-0"));
        QCOMPARE(entries.at(0).playedAtMs, submissions(server).at(0).playedAtMs);
        QCOMPARE(entries.at(1).playedAtMs, submissions(server).at(1).playedAtMs);
        QVERIFY(entries.at(1).playedAtMs > entries.at(0).playedAtMs);
    }

    void thePrivateModeAndTheSwitchKeepThePlaysOutOfTheHistory()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        // Private mode: the play counts by the time, but nothing is stored, neither for the server nor in the history.
        f.scrobbler->setPrivateMode(true);
        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        clock.advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(history(f.session).isEmpty());

        // The switch "Scrobble plays" is off: the same rule, so the history stays empty too.
        f.scrobbler->setPrivateMode(false);
        f.scrobbler->setEnabled(false);
        f.playback.playSong(QVariant::fromValue(song(1)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        clock.advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(history(f.session).isEmpty());

        // Both are off again: the next play that counts is in the history.
        f.scrobbler->setEnabled(true);
        f.playback.playSong(QVariant::fromValue(song(2)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(history(f.session).size(), 1, waitMs);
        QCOMPARE(history(f.session).first().song.id, QStringLiteral("s0-0-2"));
    }

    void aServerThatDoesNotAnswerKeepsThePlayInTheHistoryToo()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        f.scrobbler->queue()->setTimings(50, 1);

        f.playback.playSong(QVariant::fromValue(song(3)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        // The server goes away while the song plays. The play for the server waits in the queue, and the history has it at once.
        server.offline = true;
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->pendingCount(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history(f.session).size(), 1, waitMs);
        QCOMPARE(history(f.session).first().song.id, QStringLiteral("s0-0-3"));
        QVERIFY(submissions(server).isEmpty());
    }

    void aSeekDoesNotCountAsPlayTime()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 200, waitMs);
        clock.advance(10'000);
        // The user jumps far ahead. The position of the song is not the played time.
        f.playback.controller()->seek(3500);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() >= 3500, waitMs);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        // The song ends. It played 10 seconds of 200.
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback.controller()->isPlaying(), waitMs);
        QVERIFY(submissions(server).isEmpty());
    }

    void aSeekByANewStreamIsNoNewPlayAndKeepsThePlayedTime()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        // A longer stream, so that the song does not end during the test.
        const QString longPath = m_audio.filePath(QStringLiteral("long.wav"));
        QVERIFY(writeClickTrack(longPath, 30));
        QFile longFile(longPath);
        QVERIFY(longFile.open(QIODevice::ReadOnly));
        server.streamData = longFile.readAll();

        // The song is above the limit, so the seek starts a new stream at the offset.
        f.playback.setMaxStreamBitRate(192);
        Song limited = song(0);
        limited.bitRate = 900;
        f.playback.playSong(QVariant::fromValue(limited));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 200, waitMs);
        clock.advance(60'000);
        f.playback.controller()->seek(5000);
        QTRY_VERIFY_WITH_TIMEOUT(
            [&server]() {
                const auto requests = server.http().requests();
                return std::any_of(requests.begin(), requests.end(), [](const MockRequest &request) {
                    return request.query.queryItemValue(QStringLiteral("timeOffset")) == QLatin1String("5");
                });
            }(),
            waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() >= 5000 && f.playback.controller()->isPlaying() && !f.playback.controller()->isLoading(), waitMs);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        // The 60 seconds before the reload still count: 60 and 45 seconds make the 100 seconds.
        clock.advance(45'000);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(nowPlaying(server).size(), 1);
    }

    void aPauseDoesNotCountAsPlayTime()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(60'000);
        f.playback.controller()->pause();
        QTRY_VERIFY_WITH_TIMEOUT(!f.playback.controller()->isPlaying(), waitMs);
        clock.advance(3'600'000);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        f.playback.controller()->play();
        clock.advance(30'000); // 90 seconds in all.
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        clock.advance(10'000);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        // Pause and play are one play: there is one "now playing" call.
        QCOMPARE(nowPlaying(server).size(), 1);
    }

    void stoppingBeforeTheThresholdSendsNoSubmissionAndTheNextStartIsANewPlay()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(halfMs - 1000);
        f.playback.controller()->stop();
        QTest::qWait(300);
        QVERIFY(submissions(server).isEmpty());

        clock.advance(5000);
        f.playback.controller()->play();
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).playedAtMs, clock.epoch);
        // The time of the first play is gone: the new play needs its own 100 seconds.
        clock.advance(halfMs - 1000);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
    }

    void aChangeOfTheQueueStartsAPlayAndTheOldPlayDoesNotCount()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(halfMs - 1000);
        f.playback.playSong(QVariant::fromValue(song(1)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).songId, QStringLiteral("s0-0-1"));
        clock.advance(5000);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
    }

    void everySongOfAGaplessChangeIsItsOwnPlay()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.controller()->playSongs(songs(2));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        const qint64 firstStart = clock.epoch;
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-0"));
        QCOMPARE(submissions(server).first().playedAtMs, firstStart);

        // The first file ends and the second file starts without a gap.
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).songId, QStringLiteral("s0-0-1"));
        QCOMPARE(nowPlaying(server).at(1).playedAtMs, clock.epoch);
        QCOMPARE(submissions(server).size(), 1);
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 2, waitMs);
        QCOMPARE(submissions(server).at(1).songId, QStringLiteral("s0-0-1"));
    }

    void aRepeatIsANewPlayWithItsOwnTime()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(0)));
        f.playback.queue()->setRepeat(PlayQueueModel::RepeatOne); // The song plays once more.
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        const qint64 firstStart = clock.epoch;
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);

        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).songId, QStringLiteral("s0-0-0"));
        const qint64 secondStart = nowPlaying(server).at(1).playedAtMs;
        QCOMPARE(secondStart, clock.epoch);
        QVERIFY(secondStart > firstStart);
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 2, waitMs);
        QCOMPARE(submissions(server).at(0).playedAtMs, firstStart);
        QCOMPARE(submissions(server).at(1).playedAtMs, secondStart);
        // Two plays of the same song are two counts.
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlayCount(f.session, QStringLiteral("s0-0-0")), qint64(2), waitMs);
    }

    void thePrivateModeAndTheSwitchStopAllScrobbles()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        QVERIFY(f.scrobbler->isEnabled());
        QVERIFY(!f.scrobbler->isPrivateMode());
        QVERIFY(f.scrobbler->isRecording());

        f.scrobbler->setPrivateMode(true);
        QVERIFY(!f.scrobbler->isRecording());
        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        clock.advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(server.scrobbles.isEmpty());
        QCOMPARE(f.scrobbler->pendingCount(), 0);

        // The mode goes off during a play: the play started in private mode, but it counts when it has the time.
        f.scrobbler->setPrivateMode(false);
        f.scrobbler->setEnabled(false);
        QVERIFY(!f.scrobbler->isRecording());
        f.playback.playSong(QVariant::fromValue(song(1)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        clock.advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(server.scrobbles.isEmpty());

        f.scrobbler->setEnabled(true);
        f.playback.playSong(QVariant::fromValue(song(2)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-2"));
    }

    void aPrivateModeThatStartsDuringAPlayStopsTheSubmission()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        f.playback.playSong(QVariant::fromValue(song(0)));
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        f.scrobbler->setPrivateMode(true);
        clock.advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        QCOMPARE(f.scrobbler->pendingCount(), 0);
    }

    void anOfflineServerKeepsThePlayAndTheQueueSendsItLater()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        f.scrobbler->queue()->setTimings(50, 1);

        f.playback.playSong(QVariant::fromValue(song(3)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        // The server goes away while the song plays. The song is in the buffer of the player.
        server.offline = true;
        const qint64 started = clock.epoch;
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->pendingCount(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")) >= 3, waitMs);
        QVERIFY(submissions(server).isEmpty());

        server.offline = false;
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-3"));
        // The time is the time of the start and not the time of the late send.
        QCOMPARE(submissions(server).first().playedAtMs, started);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->pendingCount(), 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlayCount(f.session, QStringLiteral("s0-0-3")), qint64(1), waitMs);
    }

    void quitWaitsForTheAnswerOfAPlayInFlight()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        f.playback.playSong(QVariant::fromValue(song(4)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        server.latencyMs = 700;
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->queue()->scrobblesInFlight(), 1, waitMs);
        QElapsedTimer timer;
        timer.start();
        f.scrobbler->shutdown();
        QCOMPARE(f.scrobbler->queue()->scrobblesInFlight(), 0);
        QVERIFY(timer.elapsed() < Scrobbler::kShutdownWaitMs);
        QCOMPARE(submissions(server).size(), 1);
        QCOMPARE(f.scrobbler->pendingCount(), 0);
    }

    void quitWaitsOnlyAShortTimeForAnAnswer()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);
        f.playback.playSong(QVariant::fromValue(song(4)));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
        server.latencyMs = 6000;
        clock.advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->queue()->scrobblesInFlight(), 1, waitMs);
        QElapsedTimer timer;
        timer.start();
        f.scrobbler->shutdown();
        QVERIFY(timer.elapsed() >= Scrobbler::kShutdownWaitMs - 500); // The timer of Qt can fire a little early.
        QVERIFY(timer.elapsed() < Scrobbler::kShutdownWaitMs + 1500);
    }

    void aPlayThatWaitsGoesOutAtTheNextStart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        FakeClock clock;
        qint64 started = 0;
        {
            Fixture f(this, server, &clock);
            f.connectToServer(server);
            f.scrobbler->queue()->setTimings(60000, 1);
            f.playback.playSong(QVariant::fromValue(song(4)));
            QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 300, waitMs);
            QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
            server.offline = true;
            started = clock.epoch;
            clock.advance(halfMs);
            QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->pendingCount(), 1, waitMs);
            // The first send must end with the answer "offline" before the program stops. A request that is still on
            // its way would reach the server after it is online again and the play would count twice.
            QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")), 2, waitMs);
        }
        QVERIFY(submissions(server).isEmpty());

        // The program starts again with the same folders. The profile and the password come back by themselves.
        server.offline = false;
        Fixture f(this, server, &clock);
        QTRY_COMPARE_WITH_TIMEOUT(f.session.state(), Session::Ready, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-4"));
        QCOMPARE(submissions(server).first().playedAtMs, started);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->pendingCount(), 0, waitMs);
        // The play went out once.
        QTest::qWait(300);
        QCOMPARE(submissions(server).size(), 1);
    }

    void aRadioStreamNeverSendsNowPlayingOrScrobbleOrHistory()
    {
        FakeNavidrome server(1, 1, 2);
        QVERIFY(server.start());
        MockHttpServer radioServer;
        QVERIFY(radioServer.start());
        radioServer.setHandler([this](const MockRequest &) {
            MockResponse response;
            response.contentType = "audio/wav";
            response.body = m_wav;
            return response;
        });

        FakeClock clock;
        Fixture f(this, server, &clock);
        f.connectToServer(server);

        Song radio;
        radio.id = QStringLiteral("r1");
        radio.title = QStringLiteral("Radio One");
        radio.streamUrl = radioServer.url().toString() + QStringLiteral("/live.wav");
        radio.durationMs = 200'000;

        f.playback.playSong(QVariant::fromValue(radio));
        QTRY_VERIFY_WITH_TIMEOUT(f.playback.controller()->positionMs() > 200, waitMs);
        clock.advance(halfMs);
        QTest::qWait(1300);

        QVERIFY(server.scrobbles.isEmpty());
        QCOMPARE(f.scrobbler->pendingCount(), 0);
        QVERIFY(history(f.session).isEmpty());
    }
};

QTEST_MAIN(TestScrobbler)
#include "tst_scrobbler.moc"
