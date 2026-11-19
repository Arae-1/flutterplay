// SPDX-License-Identifier: GPL-3.0-or-later
// A host and a member in one process, each with the real Playback object, on localhost, with the null audio output.
// The server is the fake server. It sends the stream like a server that transcodes: no length, no seek, a limited rate.
// No test talks to a real server.
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "testing/silentmp3.h"
#include "ui/glue/playback.h"
#include "core/library/playhistorystore.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/session.h"

#include <KLocalizedString>

#include <QElapsedTimer>
#include <QSet>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <algorithm>
#include <clocale>
#include <memory>

using namespace Araeplay;
using namespace Araeplay::Testing;

namespace
{
constexpr int waitMs = 30'000;
/// The length of the songs of the fake server in milliseconds. The Subsonic API gives 200 s and the native API gives 200.44 s.
constexpr qint64 libraryLengthMinMs = 200'000;
constexpr qint64 libraryLengthMaxMs = 200'440;
/// The stream is shorter than the library length, so a test does not depend on the end of the file.
constexpr int streamSeconds = 120;
} // namespace

/// The clock of the play time of the scrobbler. The time stands still until a test moves it.
struct FakeClock {
    static constexpr qint64 baseEpoch = 1'700'000'000'000;
    qint64 monotonic = 1000;
    qint64 epoch = baseEpoch;
    void advance(qint64 ms)
    {
        monotonic += ms;
        epoch += ms;
    }
};

/// One device: a session for the fake server, and a Playback object. With a fake clock the device has a scrobbler too.
struct Device {
    /// @param detectCapabilities true: the device reads the capabilities of the server (the restore of the queue does it)
    Device(const QString &name, FakeNavidrome &server, MemoryCredentialStore &credentials, FakeClock *clock = nullptr, bool detectCapabilities = false)
        : data(), cache()
        , session(data.path(), cache.path(), &credentials)
        , playback(&session)
        , name(name)
    {
        playback.setGroupDiscovery(&publisher, &browserBackend);
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!playback.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        playback.setRestoreQueue(detectCapabilities);
        if (clock) {
            scrobbler = std::make_unique<Scrobbler>(&session, &playback,
                                                    PlayTracker::Clock{[clock] { return clock->monotonic; }, [clock] { return clock->epoch; }});
        }
        session.start();
        session.connectToServer(QString(), server.url().toString(), server.user, server.password);
        session.confirmPlainHttp();
    }

    PlaybackController *controller() const
    {
        return playback.controller();
    }
    GroupPlayback *group() const
    {
        return playback.group();
    }
    QString currentId() const
    {
        return playback.controller()->queue()->currentSong().id;
    }
    bool playingNow(const QString &songId) const
    {
        return controller()->isPlaying() && currentId() == songId && controller()->audioPts().value_or(-1.0) >= 0.0;
    }

    QTemporaryDir data;
    QTemporaryDir cache;
    FakePublisher publisher;
    FakeBrowserBackend browserBackend;
    Session session;
    Playback playback;
    std::unique_ptr<Scrobbler> scrobbler;
    QString name;
};

class TestGroupGlue : public QObject
{
    Q_OBJECT

private:
    MemoryCredentialStore m_credentials;

    /// A server whose stream is an unsized MP3 at three times the speed of the playback, like a transcoding server on a fast link.
    static void configureTranscodingServer(FakeNavidrome &server, int bytesPerSecond = 3 * silentMp3BytesPerSecond)
    {
        server.streamData = silentMp3(streamSeconds);
        server.streamUnsized = true;
        server.streamBytesPerSecond = bytesPerSecond;
    }


    /// The values of "timeOffset" of the stream requests that the server got, in order. A request without the argument is not in the list.
    static QList<int> streamOffsets(FakeNavidrome &server)
    {
        QList<int> offsets;
        for (const MockRequest &request : server.http().requests()) {
            if (request.path == QLatin1String("/rest/stream") && request.query.hasQueryItem(QStringLiteral("timeOffset"))) {
                offsets.append(request.query.queryItemValue(QStringLiteral("timeOffset")).toInt());
            }
        }
        return offsets;
    }

    /// The host plays an album under a limit of the stream bit rate, on a transcoding stream at the speed of the playback, and the member joins
    /// after @p playedMs. The member waits until it plays.
    struct LateGroup {
        LateGroup(TestGroupGlue &test, int limit, int bytesPerSecond, int playedMs)
            : server(1, 2, 3)
        {
            configureTranscodingServer(server, bytesPerSecond);
            QVERIFY(server.start());
            host = std::make_unique<Device>(QStringLiteral("host"), server, test.m_credentials, nullptr, true);
            member = std::make_unique<Device>(QStringLiteral("member"), server, test.m_credentials, nullptr, true);
            waitForLibrary(*host);
            waitForLibrary(*member);
            host->playback.setMaxStreamBitRate(limit);
            member->playback.setMaxStreamBitRate(limit);
            QVERIFY(host->group()->host(QStringLiteral("Room"), QStringLiteral("Room"), GroupMode::Equal));
            host->playback.play(album(0), 0);
            QTRY_VERIFY_WITH_TIMEOUT(host->playingNow(QStringLiteral("s0-0-0")), waitMs);
            QTest::qWait(playedMs);
            joinTimer.start();
            member->group()->join(QStringLiteral("127.0.0.1"), host->group()->port(), host->group()->joinKey(), QStringLiteral("Sam"));
            QTRY_VERIFY_WITH_TIMEOUT(member->group()->inGroup(), 15'000);
        }

        /// The difference of the positions of the member and the host, in seconds. A large value when one of them does not play.
        double difference() const
        {
            const std::optional<double> hostPts = host->controller()->audioPts();
            const std::optional<double> memberPts = member->controller()->audioPts();
            return hostPts && memberPts && member->controller()->isPlaying() ? *memberPts - *hostPts : 1e9;
        }

        /// Wait until the member plays within @p toleranceSeconds of the host, and tell how long it took (ms since the join).
        qint64 waitForSync(double toleranceSeconds, int limitMs)
        {
            QElapsedTimer timer;
            timer.start();
            while (timer.elapsed() < limitMs && std::abs(difference()) > toleranceSeconds) {
                QTest::qWait(50);
            }
            return joinTimer.elapsed();
        }

        FakeNavidrome server;
        std::unique_ptr<Device> host;
        std::unique_ptr<Device> member;
        QElapsedTimer joinTimer;
    };

    static void waitForLibrary(Device &device)
    {
        QTRY_COMPARE_WITH_TIMEOUT(device.session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!device.session.isSyncing(), 30'000);
    }

    /// Both devices in a group. The host has the group in the given mode.
    void formGroup(Device &host, Device &member, GroupMode mode)
    {
        QVERIFY(host.group()->host(QStringLiteral("Room"), QStringLiteral("Room"), mode));
        member.group()->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member.group()->inGroup(), 15'000);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().queue.size()), 0, 1000);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().members.size()), 2, 15'000);
    }

    static QStringList submittedIds(const FakeNavidrome &server)
    {
        QStringList ids;
        for (const auto &call : server.scrobbles) {
            if (call.submission) {
                ids.append(call.songId);
            }
        }
        return ids;
    }

    /// The ids of the songs in the history of a device, the oldest play first.
    static QStringList historyIds(Device &device)
    {
        QStringList ids;
        bool done = false;
        device.session.library()->run<QStringList>(
            [](LibraryStore &store) {
                QStringList result;
                for (const PlayHistoryEntry &entry : PlayHistoryStore(store).entries(SortSpec{SortField::Time, false})) {
                    result.append(entry.song.id);
                }
                return result;
            },
            &device.session,
            [&](QStringList result) {
                ids = result;
                done = true;
            });
        static_cast<void>(QTest::qWaitFor([&done]() { return done; }, 5000));
        return ids;
    }

    static int nowPlayingCount(const FakeNavidrome &server, const QString &songId)
    {
        int count = 0;
        for (const auto &call : server.scrobbles) {
            count += !call.submission && call.songId == songId ? 1 : 0;
        }
        return count;
    }

    static QVariantMap album(int number)
    {
        return {{QStringLiteral("albumId"), QStringLiteral("al0-%1").arg(number)}};
    }

    /// How the position of the seek bar moved: the largest step back and the largest step forward between two readings.
    struct Steps {
        qint64 last = -1;
        qint64 backMs = 0;
        qint64 forwardMs = 0;
        void add(qint64 value)
        {
            if (last >= 0) {
                backMs = std::max(backMs, last - value);
                forwardMs = std::max(forwardMs, value - last);
            }
            last = value;
        }
    };

    /// The range of the length that a device showed, over a time, while the song plays.
    struct Range {
        qint64 minimum = std::numeric_limits<qint64>::max();
        qint64 maximum = 0;
        int changes = 0;
        qint64 last = -1;
        void add(qint64 value)
        {
            minimum = std::min(minimum, value);
            maximum = std::max(maximum, value);
            changes += value != last && last >= 0 ? 1 : 0;
            last = value;
        }
    };

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void theLengthOfTheSongStaysTheLengthOfTheLibraryOnEveryDevice()
    {
        FakeNavidrome server(1, 2, 3);
        configureTranscodingServer(server);
        QVERIFY(server.start());
        Device host(QStringLiteral("host"), server, m_credentials);
        Device member(QStringLiteral("member"), server, m_credentials);
        waitForLibrary(host);
        waitForLibrary(member);
        formGroup(host, member, GroupMode::Equal);

        host.playback.play(album(0), 0);
        QTRY_VERIFY_WITH_TIMEOUT(host.playingNow(QStringLiteral("s0-0-0")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(member.playingNow(QStringLiteral("s0-0-0")), waitMs);

        Range hostRange;
        Range memberRange;
        Steps hostSteps;
        Steps memberSteps;
        QElapsedTimer timer;
        timer.start();
        while (timer.elapsed() < 12'000) {
            hostRange.add(host.controller()->durationMs());
            memberRange.add(member.controller()->durationMs());
            hostSteps.add(host.controller()->positionMs());
            memberSteps.add(member.controller()->positionMs());
            QTest::qWait(50);
        }
        qInfo().noquote() << QStringLiteral("position of the seek bar, readings each 50 ms: host back %1 ms, forward %2 ms; member back %3 ms, forward %4 ms")
                                 .arg(hostSteps.backMs).arg(hostSteps.forwardMs).arg(memberSteps.backMs).arg(memberSteps.forwardMs);
        // The bar moves forward in steps of 250 ms at most, and never back.
        for (const Steps &steps : {hostSteps, memberSteps}) {
            QCOMPARE(steps.backMs, 0);
            QVERIFY2(steps.forwardMs <= 600, qPrintable(QString::number(steps.forwardMs)));
        }
        qInfo().noquote() << QStringLiteral("length shown in 12 s: host %1..%2 ms (%3 changes), member %4..%5 ms (%6 changes)")
                                 .arg(hostRange.minimum).arg(hostRange.maximum).arg(hostRange.changes)
                                 .arg(memberRange.minimum).arg(memberRange.maximum).arg(memberRange.changes);
        // The length is the length of the library. It does not change while the song plays.
        for (const Range &range : {hostRange, memberRange}) {
            QCOMPARE(range.changes, 0);
            QVERIFY(range.minimum >= libraryLengthMinMs && range.maximum <= libraryLengthMaxMs);
        }
    }

    void localPlayOfAStreamWithoutALengthKeepsTheLengthOfTheLibrary()
    {
        FakeNavidrome server(1, 2, 3);
        configureTranscodingServer(server);
        QVERIFY(server.start());
        Device device(QStringLiteral("alone"), server, m_credentials);
        waitForLibrary(device);
        device.playback.play(album(0), 0);
        QTRY_VERIFY_WITH_TIMEOUT(device.playingNow(QStringLiteral("s0-0-0")), waitMs);
        Range range;
        QElapsedTimer timer;
        timer.start();
        while (timer.elapsed() < 6000) {
            range.add(device.controller()->durationMs());
            QTest::qWait(50);
        }
        QCOMPARE(range.changes, 0);
        QVERIFY(range.minimum >= libraryLengthMinMs && range.maximum <= libraryLengthMaxMs);
    }

    void aMemberThatPlaysAnAlbumPlaysItInStepWithTheHost_data()
    {
        QTest::addColumn<int>("bytesPerSecond");
        // The server sends the stream at three times, at one and a half times, and at the speed of the playback. A stream that is not
        // faster than the playback never has the target position of a member that starts later in the part that the player has read.
        QTest::newRow("three times") << 3 * silentMp3BytesPerSecond;
        QTest::newRow("one and a half times") << 3 * silentMp3BytesPerSecond / 2;
        QTest::newRow("as fast as the playback") << silentMp3BytesPerSecond;
    }

    void aMemberThatPlaysAnAlbumPlaysItInStepWithTheHost()
    {
        QFETCH(int, bytesPerSecond);
        FakeNavidrome server(1, 2, 3);
        configureTranscodingServer(server, bytesPerSecond);
        QVERIFY(server.start());
        Device host(QStringLiteral("host"), server, m_credentials);
        Device member(QStringLiteral("member"), server, m_credentials);
        waitForLibrary(host);
        waitForLibrary(member);
        formGroup(host, member, GroupMode::Equal);

        // Something plays already. The host started it.
        host.playback.play(album(0), 0);
        QTRY_VERIFY_WITH_TIMEOUT(member.playingNow(QStringLiteral("s0-0-0")), waitMs);
        QTest::qWait(4000);

        // The member plays another album.
        member.playback.play(album(1), 1);
        const QString expected = QStringLiteral("s0-1-1");
        QTRY_COMPARE_WITH_TIMEOUT(host.group()->state().currentItemId, member.group()->state().currentItemId, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(host.playingNow(expected), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(member.playingNow(expected), waitMs);

        // Both play the same item, and the positions agree.
        QTest::qWait(3000);
        QCOMPARE(host.currentId(), expected);
        QCOMPARE(member.currentId(), expected);
        QCOMPARE(member.group()->state().currentItemId, host.group()->state().currentItemId);
        const double hostPts = host.controller()->audioPts().value_or(-1.0);
        const double memberPts = member.controller()->audioPts().value_or(-1.0);
        qInfo().noquote() << QStringLiteral("after the play of the member: host %1 s, member %2 s").arg(hostPts).arg(memberPts);
        QVERIFY(hostPts > 1.0);
        QVERIFY2(qAbs(hostPts - memberPts) < 0.3, qPrintable(QString::number(hostPts - memberPts)));
        QVERIFY(member.controller()->durationMs() >= libraryLengthMinMs && member.controller()->durationMs() <= libraryLengthMaxMs);
        QVERIFY(host.controller()->durationMs() >= libraryLengthMinMs && host.controller()->durationMs() <= libraryLengthMaxMs);
    }

    void aMemberInTheModeOfTheHostCannotReplaceTheQueueAndKeepsPlayingWhatThePlayerPlays()
    {
        FakeNavidrome server(1, 2, 3);
        configureTranscodingServer(server);
        QVERIFY(server.start());
        Device host(QStringLiteral("host"), server, m_credentials);
        Device member(QStringLiteral("member"), server, m_credentials);
        waitForLibrary(host);
        waitForLibrary(member);
        formGroup(host, member, GroupMode::HostControl);
        host.playback.play(album(0), 0);
        QTRY_VERIFY_WITH_TIMEOUT(member.playingNow(QStringLiteral("s0-0-0")), waitMs);

        QSignalSpy refused(member.group(), &GroupPlayback::commandRefused);
        member.playback.play(album(1), 1);
        QTRY_VERIFY_WITH_TIMEOUT(refused.count() >= 1, waitMs);
        // Songs that the member adds are suggestions. The queue and the song stay as they are.
        member.playback.addToQueue(album(1));
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().suggestions.size()), 3, waitMs);
        QCOMPARE(int(host.group()->state().queue.size()), 3);
        QCOMPARE(member.currentId(), QStringLiteral("s0-0-0"));
        QTest::qWait(1500);
        QVERIFY(member.playingNow(QStringLiteral("s0-0-0")));
        QVERIFY(host.playingNow(QStringLiteral("s0-0-0")));
    }

    void everyDeviceScrobblesEachSongOnceOnItsOwnAccount()
    {
        // Each device has its own server object, so the calls of the two accounts are apart. The songs and the ids are the same.
        FakeNavidrome hostServer(1, 2, 3);
        FakeNavidrome memberServer(1, 2, 3);
        configureTranscodingServer(hostServer);
        configureTranscodingServer(memberServer);
        QVERIFY(hostServer.start());
        QVERIFY(memberServer.start());
        FakeClock clock;
        Device host(QStringLiteral("host"), hostServer, m_credentials, &clock);
        // The credential store holds one password for each profile. The two servers have the same user name and password.
        Device member(QStringLiteral("member"), memberServer, m_credentials, &clock);
        waitForLibrary(host);
        waitForLibrary(member);
        formGroup(host, member, GroupMode::Equal);

        host.playback.play(album(0), 0);
        QTRY_VERIFY_WITH_TIMEOUT(host.playingNow(QStringLiteral("s0-0-0")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(member.playingNow(QStringLiteral("s0-0-0")), waitMs);
        // Both accounts show the song as playing now.
        QTRY_COMPARE_WITH_TIMEOUT(nowPlayingCount(hostServer, QStringLiteral("s0-0-0")), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlayingCount(memberServer, QStringLiteral("s0-0-0")), 1, waitMs);
        QVERIFY(submittedIds(hostServer).isEmpty());
        QVERIFY(submittedIds(memberServer).isEmpty());

        // Half of the song is played. The length is the length of the library, 200 s, so the half is 100 s or 100.22 s.
        clock.advance(101'000);
        QTRY_COMPARE_WITH_TIMEOUT(submittedIds(hostServer), QStringList{QStringLiteral("s0-0-0")}, 5000);
        QTRY_COMPARE_WITH_TIMEOUT(submittedIds(memberServer), QStringList{QStringLiteral("s0-0-0")}, 5000);

        // The next song: the member presses next. Each device starts a play and counts it once.
        member.playback.controller()->next();
        QTRY_VERIFY_WITH_TIMEOUT(host.playingNow(QStringLiteral("s0-0-1")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(member.playingNow(QStringLiteral("s0-0-1")), waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlayingCount(hostServer, QStringLiteral("s0-0-1")), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlayingCount(memberServer, QStringLiteral("s0-0-1")), 1, waitMs);
        clock.advance(101'000);
        const QStringList both{QStringLiteral("s0-0-0"), QStringLiteral("s0-0-1")};
        QTRY_COMPARE_WITH_TIMEOUT(submittedIds(hostServer), both, 5000);
        QTRY_COMPARE_WITH_TIMEOUT(submittedIds(memberServer), both, 5000);
        // Nothing comes twice.
        QTest::qWait(1500);
        QCOMPARE(submittedIds(hostServer), both);
        QCOMPARE(submittedIds(memberServer), both);
        // The time is the time of the start of the play, in milliseconds.
        QCOMPARE(hostServer.scrobbles.at(1).playedAtMs, FakeClock::baseEpoch);
        // A play in a group counts like a play at home: each device has both plays in its own history, once.
        QTRY_COMPARE_WITH_TIMEOUT(historyIds(host), both, 5000);
        QTRY_COMPARE_WITH_TIMEOUT(historyIds(member), both, 5000);
    }

    void aMemberThatJoinsLateOnATranscodedStreamStartsTheStreamAtTheTarget()
    {
        LateGroup group(*this, 128, silentMp3BytesPerSecond, 12'000);
        QVERIFY(!group.host->controller()->isPlaying() || group.host->controller()->audioPts().value_or(0.0) > 10.0);
        const qint64 syncedMs = group.waitForSync(0.4, 20'000);
        qInfo().noquote() << QStringLiteral("late join, transcoded stream: in step after %1 ms, difference %2 s").arg(syncedMs).arg(group.difference());
        QVERIFY2(std::abs(group.difference()) <= 0.4, qPrintable(QString::number(group.difference())));
        // The stream of the member starts at the target (a whole second of the song), and it was not loaded again and again.
        const QList<int> offsets = streamOffsets(group.server);
        QVERIFY2(!offsets.isEmpty() && offsets.size() <= 2, qPrintable(QString::number(offsets.size())));
        QVERIFY(offsets.first() >= 12);
        // After a time the difference is still small.
        QTest::qWait(8000);
        QVERIFY2(std::abs(group.difference()) <= 0.3, qPrintable(QString::number(group.difference())));
        QVERIFY(streamOffsets(group.server).size() <= 2);
    }

    void aMemberOnATranscodedStreamFollowsASeekOfTheHostAndAResumeAfterAPause()
    {
        LateGroup group(*this, 128, silentMp3BytesPerSecond, 1000);
        QVERIFY(group.waitForSync(0.4, 20'000) >= 0);
        QVERIFY(std::abs(group.difference()) <= 0.4);
        const int requestsBefore = streamOffsets(group.server).size();

        // The host seeks far ahead. The member cannot read to there in time.
        group.host->controller()->seek(70'000);
        QTRY_VERIFY_WITH_TIMEOUT(group.member->controller()->audioPts().value_or(0.0) > 69.0, waitMs);
        group.waitForSync(0.4, 20'000);
        qInfo().noquote() << QStringLiteral("seek of the host: difference %1 s").arg(group.difference());
        QVERIFY2(std::abs(group.difference()) <= 0.4, qPrintable(QString::number(group.difference())));
        QVERIFY(streamOffsets(group.server).size() > requestsBefore);
        QVERIFY(streamOffsets(group.server).size() <= requestsBefore + 3);

        // A long pause and a resume.
        group.host->controller()->pause();
        QTest::qWait(12'000);
        group.host->controller()->play();
        group.waitForSync(0.4, 20'000);
        qInfo().noquote() << QStringLiteral("resume after a pause: difference %1 s").arg(group.difference());
        QVERIFY2(std::abs(group.difference()) <= 0.4, qPrintable(QString::number(group.difference())));
        QVERIFY(streamOffsets(group.server).size() <= requestsBefore + 6);
    }

    void theNextTrackOfATranscodedStreamStartsAtTheStartAndHasNoOffset()
    {
        LateGroup group(*this, 128, silentMp3BytesPerSecond, 1000);
        group.waitForSync(0.4, 20'000);
        const int offsetsBefore = streamOffsets(group.server).size();
        group.host->controller()->next();
        QTRY_VERIFY_WITH_TIMEOUT(group.host->playingNow(QStringLiteral("s0-0-1")), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(group.member->playingNow(QStringLiteral("s0-0-1")), waitMs);
        group.waitForSync(0.4, 20'000);
        QVERIFY2(std::abs(group.difference()) <= 0.4, qPrintable(QString::number(group.difference())));
        // The streams of the next song are streams of the whole song.
        QCOMPARE(streamOffsets(group.server).size(), offsetsBefore);
        for (const MockRequest &request : group.server.http().requests()) {
            if (request.path == QLatin1String("/rest/stream") && request.query.queryItemValue(QStringLiteral("id")) == QLatin1String("s0-0-1")) {
                QVERIFY(!request.query.hasQueryItem(QStringLiteral("timeOffset")));
            }
        }
    }

    void withoutALimitTheStreamHasNoOffset()
    {
        LateGroup group(*this, 0, silentMp3BytesPerSecond, 8000);
        QTest::qWait(8000);
        QVERIFY(group.member->controller()->isPlaying());
        group.host->controller()->seek(60'000);
        QTest::qWait(4000);
        QVERIFY(streamOffsets(group.server).isEmpty());
    }
};

QTEST_MAIN(TestGroupGlue)


#include "tst_groupglue.moc"
