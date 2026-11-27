// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_scrobbler.cpp to the Rust QObject Scrobbler (crate flutterplay_desktop, module scrobbler). The core
// runs on the fake server, as in the application. The case names are the names of tst_scrobbler.cpp.
//
// The clock of the play time is the fake clock of the scrobbling tests (scrobble_clock_fake, scrobble_clock_advance). The scripted audio
// player does not run the audio: the test sets the position (scripted_set_position) and ends a song (scripted_finish_song).
//
// DIFFERENCES FROM tst_scrobbler.cpp (see the report of the slice):
//  - The Rust objects change when the core answers, so the checks wait (QTRY) for the value where the C++ test waits.
//  - The history and the play count are read with the test hooks history_rows and song_play_count, not with the C++ store.
//  - The timings of the write queue come from the test platform (write_queue_timings), which the core takes at its start.
//  - The end of the program is the method shutdown of the Rust object (the core waits for the plays in flight).
//  - The cases that seek into a new stream (HTTP timeOffset) are QSKIP: the scripted player does not open streams.
#include "flutterplay_desktop/src/app_settings.cxxqt.h"
#include "flutterplay_desktop/src/backend.cxxqt.h"
#include "flutterplay_desktop/src/play_queue_model.cxxqt.h"
#include "flutterplay_desktop/src/playback.cxxqt.h"
#include "flutterplay_desktop/src/playback_controller.cxxqt.h"
#include "flutterplay_desktop/src/radio.cxxqt.h"
#include "flutterplay_desktop/src/scrobbler.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "ui/shim/recordsdata.h"
#include "testing/fakenavidrome.h"
#include "testing/metaobjectdump.h"

#include <KLocalizedString>

#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <memory>
#include <string>

using namespace Flutterplay;
using namespace Flutterplay::Testing;

namespace
{
constexpr int waitMs = 15'000;
/// The songs of the fake server are about 200 seconds long (200 440 ms in the core). A play counts after half of the length.
constexpr qint64 halfMs = 100'220;
/// The wall-clock time at which the fake clock starts (scrobble_clock_fake).
constexpr qint64 baseEpoch = 1'700'000'000'000;

/// The record of a song of the fake server, as the library gives it. The UI sends this record to the core on a play.
Song song(int index)
{
    Song result;
    result.id = QStringLiteral("s0-0-%1").arg(index);
    // The texts differ from the library values (the fake server names the song "Song 0000-0-02"). So the history shows the record of the play.
    result.title = result.id;
    result.artistName = QStringLiteral("Record artist");
    result.albumId = QStringLiteral("al0-0");
    result.albumName = QStringLiteral("Record album");
    result.durationMs = 200'440;
    return result;
}

QList<FakeNavidrome::ScrobbleCall> submissions(const FakeNavidrome &server)
{
    QList<FakeNavidrome::ScrobbleCall> result;
    for (const auto &call : server.scrobbles) {
        if (call.submission) {
            result.append(call);
        }
    }
    return result;
}

QList<FakeNavidrome::ScrobbleCall> nowPlaying(const FakeNavidrome &server)
{
    QList<FakeNavidrome::ScrobbleCall> result;
    for (const auto &call : server.scrobbles) {
        if (!call.submission) {
            result.append(call);
        }
    }
    return result;
}

/// One row of the history: the song id, the time of the start, and the display fields of the song.
struct HistoryRow {
    QString songId;
    qint64 playedAtMs = 0;
    QString title;
    QString artistName;
    QString albumName;
    qint64 durationMs = 0;
};

QList<HistoryRow> history()
{
    QList<HistoryRow> rows;
    const auto rawRows = history_rows();
    for (const auto &text : rawRows) {
        const QStringList fields = QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size())).split(QLatin1Char('|'));
        if (fields.size() != 6) {
            continue;
        }
        rows.append({fields.at(0), fields.at(1).toLongLong(), fields.at(2), fields.at(3), fields.at(4), fields.at(5).toLongLong()});
    }
    return rows;
}

qint64 cachedPlayCount(const QString &songId)
{
    const QByteArray id = songId.toUtf8();
    return song_play_count(::rust::Str(id.constData(), static_cast<size_t>(id.size())));
}
} // namespace

class TestScrobblerRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_data;
    QTemporaryDir m_cache;
    ::rust::Box<TestWallet> m_wallet = new_test_wallet();

    struct Fixture {
        std::unique_ptr<Backend> session;
        std::unique_ptr<Rust::Playback> playback;
        std::unique_ptr<Rust::Scrobbler> scrobbler;
        std::unique_ptr<Rust::RadioStations> radio;
    };

    /// Make the objects and wait until the backend is ready and its first sync has ended. The fake clock starts again when
    /// `resetClock` is true. The QTRY macros need a void function.
    void makeFixture(FakeNavidrome &server, Fixture &f, bool resetClock = true)
    {
        stop_test_app();
        const std::string data = m_data.path().toStdString();
        const std::string cache = m_cache.path().toStdString();
        prepare_test_app_scripted(::rust::Str(data), ::rust::Str(cache), *m_wallet);
        if (resetClock) {
            scrobble_clock_fake(true);
        }
        f.session = std::make_unique<Backend>();
        f.session->start();
        f.playback = std::make_unique<Rust::Playback>();
        f.scrobbler = std::make_unique<Rust::Scrobbler>();
        f.radio = std::make_unique<Rust::RadioStations>();
        f.session->connectToServer(QString(), server.url().toString(), server.user, server.password);
        f.session->confirmPlainHttp();
        QTRY_COMPARE_WITH_TIMEOUT(f.session->getState(), Backend::BackendState::Ready, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(!f.session->getSyncing(), 30'000);
    }

    static Rust::PlaybackController &controllerOf(Fixture &f)
    {
        return *f.playback->getController();
    }

    /// Start the scripted audio at a position. The scripted player does not advance by itself.
    static void playing(Fixture &f, qint64 positionMs)
    {
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("loading").toBool() && controllerOf(f).property("playing").toBool(), waitMs);
        scripted_set_position(positionMs);
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("positionMs").toLongLong() >= positionMs, waitMs);
    }

    /// Play a song on the fake server, as the C++ test does. The scripted engine gets the length of the song of the server.
    static void play(Fixture &f, int index)
    {
        f.playback->playSong(QVariant::fromValue(song(index)));
        const QString id = song(index).id;
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("currentSong").value<Song>().id, id, waitMs);
        waitPlaying(f);
        scripted_set_duration(200'000);
    }

    /// Wait until the scripted audio plays (the tracker counts only while the audio runs).
    static void waitPlaying(Fixture &f)
    {
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
    }

private Q_SLOTS:
    void initTestCase()
    {
        KLocalizedString::setApplicationDomain("flutterplay");
        QVERIFY(m_data.isValid());
        QVERIFY(m_cache.isValid());
    }

    void init()
    {
        stop_test_app();
        QDir(m_data.path()).removeRecursively();
        QDir(m_cache.path()).removeRecursively();
        scrobble_clock_fake(false);
        write_queue_timings(0, 0);
    }

    void cleanup()
    {
        stop_test_app();
        scrobble_clock_fake(false);
        write_queue_timings(0, 0);
    }

    void theSettingsStartOnAndPublicAndAreRemembered()
    {
        FakeNavidrome server(1, 1, 1);
        QVERIFY(server.start());
        QTemporaryDir config;
        QVERIFY(config.isValid());
        const QString file = config.filePath(QStringLiteral("rc"));
        {
            Fixture f;
            makeFixture(server, f);
            Rust::AppSettings settings;
            settings.setConfigPath(file);
            settings.load();
            settings.bindCore();
            settings.bindScrobbler(f.scrobbler.get());
            QVERIFY(f.scrobbler->property("enabled").toBool());
            QVERIFY(!f.scrobbler->property("privateMode").toBool());
            f.scrobbler->setPrivateMode(true);
            f.scrobbler->setEnabled(false);
            QTRY_VERIFY_WITH_TIMEOUT(!settings.scrobbleEnabled(), waitMs);
            QTRY_VERIFY_WITH_TIMEOUT(settings.scrobblePrivateMode(), waitMs);
            settings.unbindScrobbler();
            settings.shutdown();
        }
        Fixture f;
        makeFixture(server, f);
        Rust::AppSettings settings;
        settings.setConfigPath(file);
        settings.load();
        settings.bindCore();
        settings.bindScrobbler(f.scrobbler.get());
        QTRY_VERIFY_WITH_TIMEOUT(!f.scrobbler->property("enabled").toBool(), waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(f.scrobbler->property("privateMode").toBool(), waitMs);
        QVERIFY(!f.scrobbler->property("recording").toBool());
        f.scrobbler->setEnabled(true);
        QVERIFY(!f.scrobbler->property("recording").toBool()); // The private mode is still on.
        f.scrobbler->setPrivateMode(false);
        QVERIFY(f.scrobbler->property("recording").toBool());
        settings.unbindScrobbler();
        settings.shutdown();
    }

    void nowPlayingGoesOutWhenTheSongStartsWithTheTimeOfTheStart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        play(f, 2);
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
        Fixture f;
        makeFixture(server, f);
        const qint64 before = cachedPlayCount(QStringLiteral("s0-0-2"));

        play(f, 2);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs - 1);
        QTest::qWait(1300); // Longer than the check of the tracker.
        QVERIFY(submissions(server).isEmpty());
        scrobble_clock_advance(1);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-2"));
        QCOMPARE(submissions(server).first().playedAtMs, baseEpoch);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->property("pendingCount").toInt(), 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlayCount(QStringLiteral("s0-0-2")), before + 1, waitMs);
    }

    void aCountedPlayIsInTheHistoryWithTheFieldsOfTheSongAndTheTimeOfTheStart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(history().isEmpty());

        play(f, 2);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs - 1);
        QTest::qWait(1300);
        QVERIFY(history().isEmpty());
        scrobble_clock_advance(1);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history().size(), 1, waitMs);
        const HistoryRow entry = history().first();
        QCOMPARE(entry.songId, QStringLiteral("s0-0-2"));
        QCOMPARE(entry.playedAtMs, submissions(server).first().playedAtMs);
        QCOMPARE(entry.playedAtMs, baseEpoch);
        // The texts are those of the record of the play, not those of the library.
        QCOMPARE(entry.title, song(2).title);
        QCOMPARE(entry.artistName, song(2).artistName);
        QCOMPARE(entry.albumName, song(2).albumName);
        QCOMPARE(entry.durationMs, qint64(200'440));
        // The play counts one time.
        QTest::qWait(1500);
        QCOMPARE(history().size(), 1);
    }

    void aPlayThatDoesNotCountLeavesNoEntry()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        // A stop before the half of the song, and then the next song that counts.
        play(f, 0);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs / 2);
        QTest::qWait(1300);
        play(f, 1);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history().size(), 1, waitMs);
        QCOMPARE(history().first().songId, QStringLiteral("s0-0-1"));
    }

    void aRepeatMakesAnEntryForEachPlay()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 0);
        f.playback->getQueue()->setRepeat(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOne);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        // The song ends, and the repeat plays it again.
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 2, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history().size(), 2, waitMs);
        const QList<HistoryRow> entries = history();
        QCOMPARE(entries.at(0).songId, QStringLiteral("s0-0-0"));
        QCOMPARE(entries.at(1).songId, QStringLiteral("s0-0-0"));
        QCOMPARE(entries.at(0).playedAtMs, submissions(server).at(0).playedAtMs);
        QCOMPARE(entries.at(1).playedAtMs, submissions(server).at(1).playedAtMs);
        QVERIFY(entries.at(1).playedAtMs > entries.at(0).playedAtMs);
    }

    void thePrivateModeAndTheSwitchKeepThePlaysOutOfTheHistory()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        // Private mode: the play counts by the time, but nothing is stored, neither for the server nor in the history.
        f.scrobbler->setPrivateMode(true);
        play(f, 0);
        playing(f, 500);
        scrobble_clock_advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(history().isEmpty());

        // The switch "Scrobble plays" is off: the same rule, so the history stays empty too.
        f.scrobbler->setPrivateMode(false);
        f.scrobbler->setEnabled(false);
        play(f, 1);
        playing(f, 500);
        scrobble_clock_advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(history().isEmpty());

        // Both are off again: the next play that counts is in the history.
        f.scrobbler->setEnabled(true);
        play(f, 2);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(history().size(), 1, waitMs);
        QCOMPARE(history().first().songId, QStringLiteral("s0-0-2"));
    }

    void aServerThatDoesNotAnswerKeepsThePlayInTheHistoryToo()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        write_queue_timings(50, 1);
        Fixture f;
        makeFixture(server, f);

        play(f, 3);
        playing(f, 500);
        // The server goes away while the song plays. The play for the server waits in the queue, and the history has it at once.
        server.offline = true;
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->property("pendingCount").toInt(), 1, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(history().size(), 1, waitMs);
        QCOMPARE(history().first().songId, QStringLiteral("s0-0-3"));
        QVERIFY(submissions(server).isEmpty());
    }

    void aSeekDoesNotCountAsPlayTime()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 0);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        playing(f, 500);
        scrobble_clock_advance(10'000);
        // The user jumps far ahead. The position of the song is not the played time.
        f.playback->getController()->seek(3500);
        playing(f, 3500);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        // The song ends. It played 10 seconds of 200.
        scripted_finish_song();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
        QVERIFY(submissions(server).isEmpty());
    }

    void aSeekByANewStreamIsNoNewPlayAndKeepsThePlayedTime()
    {
        QSKIP("needs the HTTP stream: the seek of a song above the bit rate limit opens a new stream at the offset (timeOffset), and the scripted player does not open streams");
    }

    void aPauseDoesNotCountAsPlayTime()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 0);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(60'000);
        controllerOf(f).pause();
        QTRY_VERIFY_WITH_TIMEOUT(!controllerOf(f).property("playing").toBool(), waitMs);
        scrobble_clock_advance(3'600'000);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        controllerOf(f).play();
        QTRY_VERIFY_WITH_TIMEOUT(controllerOf(f).property("playing").toBool(), waitMs);
        scrobble_clock_advance(30'000); // 90 seconds in all.
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        // The half of the song is 100 220 ms. The 90 seconds above are not enough.
        scrobble_clock_advance(halfMs - 90'000);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        // Pause and play are one play: there is one "now playing" call.
        QCOMPARE(nowPlaying(server).size(), 1);
    }

        void stoppingBeforeTheThresholdSendsNoSubmissionAndTheNextStartIsANewPlay()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 0);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs - 1000);
        controllerOf(f).stop();
        QTest::qWait(300);
        QVERIFY(submissions(server).isEmpty());
        scrobble_clock_advance(5000);
        controllerOf(f).play();
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).playedAtMs, baseEpoch + halfMs - 1000 + 5000);
        // The time of the first play is gone: the new play needs its own 100 seconds.
        scrobble_clock_advance(halfMs - 1000);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
    }

    void aChangeOfTheQueueStartsAPlayAndTheOldPlayDoesNotCount()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 0);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs - 1000);
        play(f, 1);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).songId, QStringLiteral("s0-0-1"));
        scrobble_clock_advance(5000);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
    }

    void everySongOfAGaplessChangeIsItsOwnPlay()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        QList<Song> list;
        list.append(song(0));
        list.append(song(1));
        QVariantList variants;
        for (const Song &item : std::as_const(list)) {
            variants.append(QVariant::fromValue(item));
        }
        f.playback->playSongList(variants);
        QTRY_COMPARE_WITH_TIMEOUT(controllerOf(f).property("currentSong").value<Song>().id, QStringLiteral("s0-0-0"), waitMs);
        waitPlaying(f);
        scripted_set_duration(200'000);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        const qint64 firstStart = baseEpoch;
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-0"));
        QCOMPARE(submissions(server).first().playedAtMs, firstStart);
        // The first file ends and the second file starts without a gap.
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).songId, QStringLiteral("s0-0-1"));
        QCOMPARE(nowPlaying(server).at(1).playedAtMs, baseEpoch + halfMs);
        QCOMPARE(submissions(server).size(), 1);
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 2, waitMs);
        QCOMPARE(submissions(server).at(1).songId, QStringLiteral("s0-0-1"));
    }

    void aRepeatIsANewPlayWithItsOwnTime()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 0);
        f.playback->getQueue()->setRepeat(Rust::PlayQueueModel::PlayQueueModelRepeatMode::RepeatOne); // The song plays once more.
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        const qint64 firstStart = baseEpoch;
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        scripted_finish_song();
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 2, waitMs);
        QCOMPARE(nowPlaying(server).at(1).songId, QStringLiteral("s0-0-0"));
        const qint64 secondStart = nowPlaying(server).at(1).playedAtMs;
        QCOMPARE(secondStart, baseEpoch + halfMs);
        QVERIFY(secondStart > firstStart);
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 2, waitMs);
        QCOMPARE(submissions(server).at(0).playedAtMs, firstStart);
        QCOMPARE(submissions(server).at(1).playedAtMs, secondStart);
        // Two plays of the same song are two counts.
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlayCount(QStringLiteral("s0-0-0")), qint64(2), waitMs);
    }

    void thePrivateModeAndTheSwitchStopAllScrobbles()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        QVERIFY(f.scrobbler->property("enabled").toBool());
        QVERIFY(!f.scrobbler->property("privateMode").toBool());
        QVERIFY(f.scrobbler->property("recording").toBool());

        f.scrobbler->setPrivateMode(true);
        QVERIFY(!f.scrobbler->property("recording").toBool());
        play(f, 0);
        playing(f, 500);
        scrobble_clock_advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(server.scrobbles.isEmpty());
        QCOMPARE(f.scrobbler->property("pendingCount").toInt(), 0);
        // The mode goes off during a play: the play started in private mode, but it counts when it has the time.
        f.scrobbler->setPrivateMode(false);
        f.scrobbler->setEnabled(false);
        QVERIFY(!f.scrobbler->property("recording").toBool());
        play(f, 1);
        playing(f, 500);
        scrobble_clock_advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(server.scrobbles.isEmpty());
        f.scrobbler->setEnabled(true);
        play(f, 2);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-2"));
    }

    void aPrivateModeThatStartsDuringAPlayStopsTheSubmission()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 0);
        QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
        f.scrobbler->setPrivateMode(true);
        scrobble_clock_advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(submissions(server).isEmpty());
        QCOMPARE(f.scrobbler->property("pendingCount").toInt(), 0);
    }

    void anOfflineServerKeepsThePlayAndTheQueueSendsItLater()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        write_queue_timings(50, 1);
        Fixture f;
        makeFixture(server, f);

        play(f, 3);
        playing(f, 500);
        // The server goes away while the song plays. The play waits in the queue of the writes.
        server.offline = true;
        scrobble_clock_advance(halfMs);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->property("pendingCount").toInt(), 1, waitMs);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")) >= 3, waitMs);
        QVERIFY(submissions(server).isEmpty());

        server.offline = false;
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-3"));
        // The time is the time of the start and not the time of the late send.
        QCOMPARE(submissions(server).first().playedAtMs, baseEpoch);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->property("pendingCount").toInt(), 0, waitMs);
        QTRY_COMPARE_WITH_TIMEOUT(cachedPlayCount(QStringLiteral("s0-0-3")), qint64(1), waitMs);
    }

    void quitWaitsForTheAnswerOfAPlayInFlight()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 4);
        playing(f, 500);
        server.latencyMs = 700;
        scrobble_clock_advance(halfMs);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")) >= 2, waitMs);
        QElapsedTimer timer;
        timer.start();
        f.scrobbler->shutdown();
        QVERIFY(timer.elapsed() < 2000); // The wait of the core is at most 2 seconds.
        QCOMPARE(submissions(server).size(), 1);
        QCOMPARE(f.scrobbler->property("pendingCount").toInt(), 0);
    }

    void quitWaitsOnlyAShortTimeForAnAnswer()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);

        play(f, 4);
        playing(f, 500);
        server.latencyMs = 6000;
        scrobble_clock_advance(halfMs);
        QTRY_VERIFY_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")) >= 2, waitMs);
        QElapsedTimer timer;
        timer.start();
        f.scrobbler->shutdown();
        // The wait ends after about 2 seconds, and the answer that comes later is not waited for.
        QVERIFY(timer.elapsed() >= 2000 - 500); // The timer of Qt can fire a little early.
        QVERIFY(timer.elapsed() < 2000 + 1500);
    }

    void aPlayThatWaitsGoesOutAtTheNextStart()
    {
        FakeNavidrome server(1, 1, 5);
        QVERIFY(server.start());
        write_queue_timings(60'000, 1);
        {
            Fixture f;
            makeFixture(server, f);
            play(f, 4);
            playing(f, 500);
            QTRY_COMPARE_WITH_TIMEOUT(nowPlaying(server).size(), 1, waitMs);
            server.offline = true;
            scrobble_clock_advance(halfMs);
            QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->property("pendingCount").toInt(), 1, waitMs);
            // The first send must end with the answer "offline" before the program stops. A request that is still on its way
            // would reach the server after it is online again and the play would count twice.
            QTRY_COMPARE_WITH_TIMEOUT(server.hits(QStringLiteral("/rest/scrobble")), 2, waitMs);
        }
        QVERIFY(submissions(server).isEmpty());

        // The program starts again with the same folders. The clock goes on: the play keeps its time of the start.
        server.offline = false;
        Fixture f;
        makeFixture(server, f, false);
        QTRY_COMPARE_WITH_TIMEOUT(submissions(server).size(), 1, waitMs);
        QCOMPARE(submissions(server).first().songId, QStringLiteral("s0-0-4"));
        QCOMPARE(submissions(server).first().playedAtMs, baseEpoch);
        QTRY_COMPARE_WITH_TIMEOUT(f.scrobbler->property("pendingCount").toInt(), 0, waitMs);
        // The play went out once.
        QTest::qWait(300);
        QCOMPARE(submissions(server).size(), 1);
    }

    void aRadioStreamNeverSendsNowPlayingOrScrobbleOrHistory()
    {
        FakeNavidrome server(1, 1, 2);
        const QString streamUrl = QStringLiteral("http://radio.example.test/live.wav");
        server.radioStations.append({QStringLiteral("r1"), QStringLiteral("Radio One"), streamUrl, {}, {}});
        QVERIFY(server.start());
        Fixture f;
        makeFixture(server, f);
        // The station starts through the Rust radio object, as the application does (the playback object has no radio entry).
        QTRY_VERIFY_WITH_TIMEOUT(f.radio->property("loaded").toBool(), waitMs);
        f.radio->playStation(0);
        QTRY_COMPARE_WITH_TIMEOUT(QString::fromStdString(std::string(scripted_current_url())), streamUrl, waitMs);
        playing(f, 500);
        scrobble_clock_advance(halfMs);
        QTest::qWait(1300);
        QVERIFY(server.scrobbles.isEmpty());
        QCOMPARE(f.scrobbler->property("pendingCount").toInt(), 0);
        QVERIFY(history().isEmpty());
    }

    /// The Rust object has the contract of the C++ class (Scrobbler.json: the properties, the methods, the signals).
    void theContractOfScrobblerStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/Scrobbler.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "Scrobbler.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(Testing::dumpContract(Rust::Scrobbler::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestScrobblerRs)
#include "tst_scrobbler.moc"
