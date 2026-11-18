// SPDX-License-Identifier: GPL-3.0-or-later
// The tests use a real controller on the null audio output (click tracks in a temporary folder) and a fake Discord on a local socket.
#include "core/discord/autotests/fakediscord.h"
#include "core/discord/presenceobserver.h"
#include "core/player/clicktrack.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using namespace Araeplay;
using namespace Araeplay::Testing;
using State = DiscordClient::State;

namespace
{
constexpr qint64 kNowMs = 1'700'000'000'000;
const QString kId = QStringLiteral("700000000000000001");

Song song(const QString &id, const QString &title, const QString &artist)
{
    Song result;
    result.id = id;
    result.title = title;
    result.artistName = artist;
    result.albumName = QStringLiteral("Album of ") + id;
    result.durationMs = 30'000;
    return result;
}

QJsonObject activityOf(const QJsonObject &command)
{
    return FakeDiscord::activityOf(command);
}
} // namespace

class TestPresenceObserver : public QObject
{
    Q_OBJECT

private:
    static constexpr int waitMs = 15'000;

    QTemporaryDir m_dir; ///< The sockets of the fake Discord.
    QTemporaryDir m_audio;
    QString m_file;

    struct Fixture {
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
        std::unique_ptr<PresenceObserver> observer;
        std::unique_ptr<FakeDiscord> discord;
    };

    std::unique_ptr<Fixture> makeFixture()
    {
        auto f = std::make_unique<Fixture>();
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!f->player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        f->controller = std::make_unique<PlaybackController>(&f->player, &f->queue);
        f->controller->setStreamUrlProvider([this](const Song &) {
            return m_file;
        });
        f->observer = std::make_unique<PresenceObserver>(f->controller.get());
        f->observer->setDebounceMs(30);
        f->observer->setClock([]() {
            return kNowMs;
        });
        f->observer->client()->setSocketDirectories({m_dir.path()});
        f->observer->client()->setRetryDelaysMs({60});
        f->observer->client()->setRateLimit(1000, 1000);
        f->discord = std::make_unique<FakeDiscord>(m_dir.path());
        return f;
    }

    static PresenceSettings enabledSettings()
    {
        PresenceSettings settings;
        settings.enabled = true;
        settings.applicationId = kId;
        return settings;
    }

    static void addSongs(Fixture &f, int count = 2)
    {
        QList<Song> songs;
        for (int i = 0; i < count; ++i) {
            songs.append(song(QStringLiteral("s%1").arg(i), QStringLiteral("Title %1").arg(i), QStringLiteral("Artist %1").arg(i)));
        }
        f.queue.append(songs);
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_dir.isValid());
        QVERIFY(m_audio.isValid());
        m_file = m_audio.filePath(QStringLiteral("long.wav"));
        QString error;
        QVERIFY2(writeClickTrack(m_file, 30, &error), qPrintable(error));
    }

    void offByDefaultNothingConnects()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        addSongs(*f);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 200, waitMs);
        f->controller->pause();
        f->controller->seek(5000);
        QTest::qWait(300);
        QCOMPARE(f->observer->client()->state(), State::Stopped);
        QCOMPARE(f->discord->connectionCount(), 0);
    }

    void enabledWithoutAValidIdNothingConnects()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        PresenceSettings settings = enabledSettings();
        for (const QString &id : {QString(), QStringLiteral("abc"), QStringLiteral("123")}) {
            settings.applicationId = id;
            f->observer->setSettings(settings);
        }
        addSongs(*f);
        f->controller->play();
        QTest::qWait(300);
        QCOMPARE(f->observer->client()->state(), State::Stopped);
        QCOMPARE(f->discord->connectionCount(), 0);
    }

    void discordNotRunningIsQuietWhilePlaying()
    {
        auto f = makeFixture(); // The fake server does not listen.
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_VERIFY_WITH_TIMEOUT(f->controller->positionMs() > 200, waitMs);
        QCOMPARE(f->observer->client()->state(), State::NotFound);
        // Discord starts later: the activity of the song that plays goes out.
        QVERIFY(f->discord->listen());
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, 5000);
        QCOMPARE(activityOf(f->discord->commands().last()).value(QLatin1String("details")).toString(), QStringLiteral("Title 0"));
    }

    void playingShowsSongTypeAndTimer()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        const QJsonObject activity = activityOf(f->discord->commands().last());
        QCOMPARE(activity.value(QLatin1String("type")).toInt(), 2);
        QCOMPARE(activity.value(QLatin1String("details")).toString(), QStringLiteral("Title 0"));
        QCOMPARE(activity.value(QLatin1String("state")).toString(), QStringLiteral("Artist 0"));
        QCOMPARE(activity.value(QLatin1String("assets")).toObject().value(QLatin1String("large_text")).toString(), QStringLiteral("Album of s0"));
        const qint64 start = activity.value(QLatin1String("timestamps")).toObject().value(QLatin1String("start")).toInteger();
        QVERIFY(start <= kNowMs / 1000 && start >= kNowMs / 1000 - 5);
    }

    void pauseShowsPausedWithNoTimerAndResumeBringsTheTimerBack()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        f->controller->pause();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        QJsonObject activity = activityOf(f->discord->commands().last());
        QCOMPARE(activity.value(QLatin1String("state")).toString(), QStringLiteral("Paused · Artist 0"));
        QVERIFY(!activity.contains(QLatin1String("timestamps")));
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 3, waitMs);
        activity = activityOf(f->discord->commands().last());
        QCOMPARE(activity.value(QLatin1String("state")).toString(), QStringLiteral("Artist 0"));
        QVERIFY(activity.contains(QLatin1String("timestamps")));
    }

    void seekMovesTheTimestamps()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        f->controller->seek(20'000);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        const qint64 start = activityOf(f->discord->commands().last()).value(QLatin1String("timestamps")).toObject().value(QLatin1String("start")).toInteger();
        QVERIFY2(start <= kNowMs / 1000 - 19 && start >= kNowMs / 1000 - 22, qPrintable(QString::number(start - kNowMs / 1000)));
    }

    void seekBurstGivesOneUpdate()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        for (int i = 1; i <= 15; ++i) {
            f->controller->seek(i * 1000);
        }
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        QTest::qWait(200);
        QCOMPARE(f->discord->commands().size(), 2);
    }

    void doubleSpeedChangesTheLengthOfTheBar()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        PresenceSettings settings = enabledSettings();
        settings.timer = PresenceTimer::Bar;
        f->observer->setSettings(settings);
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        QJsonObject timestamps = activityOf(f->discord->commands().last()).value(QLatin1String("timestamps")).toObject();
        QVERIFY(qAbs(timestamps.value(QLatin1String("end")).toInteger() - timestamps.value(QLatin1String("start")).toInteger() - 30) <= 1);
        f->controller->setSpeed(2.0);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        timestamps = activityOf(f->discord->commands().last()).value(QLatin1String("timestamps")).toObject();
        QVERIFY(qAbs(timestamps.value(QLatin1String("end")).toInteger() - timestamps.value(QLatin1String("start")).toInteger() - 15) <= 1);
    }

    void nextSongChangesTheText()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        f->controller->next();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        QCOMPARE(activityOf(f->discord->commands().last()).value(QLatin1String("details")).toString(), QStringLiteral("Title 1"));
    }

    void stopClearsTheActivity()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        f->controller->stop();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        QVERIFY(FakeDiscord::isClear(f->discord->commands().last()));
        QCOMPARE(f->observer->currentState().kind, PresenceState::Kind::Stopped);
    }

    void loadedPausedQueueShowsNothing()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        f->controller->restore({song(QStringLiteral("s0"), QStringLiteral("Title 0"), QStringLiteral("Artist 0"))}, 0, 10'000);
        QTRY_COMPARE(f->observer->client()->state(), State::Connected);
        QTest::qWait(300);
        QVERIFY(f->discord->commands().isEmpty());
        QCOMPARE(f->observer->currentState().kind, PresenceState::Kind::Stopped);
    }

    void switchingOffClearsAndDisconnects()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        PresenceSettings off = enabledSettings();
        off.enabled = false;
        f->observer->setSettings(off);
        QCOMPARE(f->observer->client()->state(), State::Stopped);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        QVERIFY(FakeDiscord::isClear(f->discord->commands().last()));
        f->controller->pause();
        f->controller->play();
        QTest::qWait(300);
        QCOMPARE(f->discord->commands().size(), 2);
        QCOMPARE(f->discord->connectionCount(), 1);
    }

    void shutdownClearsTheActivityAtOnce()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        f->observer->setSettings(enabledSettings());
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        f->observer->shutdown();
        QCOMPARE(f->observer->client()->state(), State::Stopped);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        QVERIFY(FakeDiscord::isClear(f->discord->commands().last()));
    }

    void changedTemplateUpdatesTheActivity()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        PresenceSettings settings = enabledSettings();
        f->observer->setSettings(settings);
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        settings.playing.details = QStringLiteral("Now: {title} ({speed})");
        f->observer->setSettings(settings);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        QCOMPARE(activityOf(f->discord->commands().last()).value(QLatin1String("details")).toString(), QStringLiteral("Now: Title 0 (1x)"));
        QCOMPARE(f->discord->connectionCount(), 1);
    }

    void sentDataHoldsNoAddress()
    {
        auto f = makeFixture();
        QVERIFY(f->discord->listen());
        PresenceSettings settings = enabledSettings();
        settings.smallImageKey = QStringLiteral("pause");
        f->observer->setSettings(settings);
        addSongs(*f);
        f->controller->play();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 1, waitMs);
        f->controller->pause();
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->commands().size(), 2, waitMs);
        for (const DiscordIpc::Frame &frame : f->discord->frames()) {
            QVERIFY(!frame.payload.contains("://"));
            QVERIFY(!frame.payload.contains(m_audio.path().toUtf8()));
        }
    }
};

QTEST_GUILESS_MAIN(TestPresenceObserver)
#include "tst_presenceobserver.moc"
