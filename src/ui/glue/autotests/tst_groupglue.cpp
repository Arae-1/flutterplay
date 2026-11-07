// SPDX-License-Identifier: GPL-3.0-or-later
// A host and a member in one process, each with the real Playback object, on localhost, with the null audio output.
// The server is the fake server. It sends the stream like a server that transcodes: no length, no seek, a limited rate.
// No test talks to a real server.
#include "testing/fakediscovery.h"
#include "testing/fakenavidrome.h"
#include "testing/memorycredentialstore.h"
#include "testing/silentmp3.h"
#include "ui/glue/playback.h"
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

/// One device: a session for the fake server, and a Playback object.
struct Device {
    Device(const QString &name, FakeNavidrome &server, MemoryCredentialStore &credentials)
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
        playback.setRestoreQueue(false);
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

    static void waitForLibrary(Device &device)
    {
        QTRY_COMPARE_WITH_TIMEOUT(device.session.state(), Session::Ready, 15'000);
        QTRY_VERIFY_WITH_TIMEOUT(!device.session.isSyncing(), 30'000);
    }

    /// Both devices in a group. The host has the group in the given mode.
    void formGroup(Device &host, Device &member, GroupMode mode)
    {
        QVERIFY(host.group()->host(QStringLiteral("Room"), mode));
        member.group()->join(QStringLiteral("127.0.0.1"), host.group()->port(), host.group()->joinKey(), QStringLiteral("Sam"));
        QTRY_VERIFY_WITH_TIMEOUT(member.group()->inGroup(), 15'000);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().queue.size()), 0, 1000);
        QTRY_COMPARE_WITH_TIMEOUT(int(host.group()->state().members.size()), 2, 15'000);
    }

    static QVariantMap album(int number)
    {
        return {{QStringLiteral("albumId"), QStringLiteral("al0-%1").arg(number)}};
    }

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
        QElapsedTimer timer;
        timer.start();
        while (timer.elapsed() < 12'000) {
            hostRange.add(host.controller()->durationMs());
            memberRange.add(member.controller()->durationMs());
            QTest::qWait(100);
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
};

QTEST_MAIN(TestGroupGlue)
#include "tst_groupglue.moc"
