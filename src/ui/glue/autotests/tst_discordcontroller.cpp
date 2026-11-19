// SPDX-License-Identifier: GPL-3.0-or-later
// Tests of the settings object of the Discord presence. The sockets are in a temporary folder: no test talks to a real Discord.
#include "core/discord/autotests/fakediscord.h"
#include "core/player/mpvplayer.h"
#include "core/player/playbackcontroller.h"
#include "ui/glue/discordcontroller.h"

#include <KConfigGroup>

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
const QString kId = QStringLiteral("700000000000000001");

Song makeSong(int number)
{
    Song song;
    song.id = QStringLiteral("s%1").arg(number);
    song.title = QStringLiteral("Song %1").arg(number);
    song.artistName = QStringLiteral("Artist %1").arg(number);
    song.albumName = QStringLiteral("Album %1").arg(number);
    song.genre = QStringLiteral("Genre %1").arg(number);
    song.year = 2000 + number;
    song.trackNumber = number;
    song.durationMs = 61'000;
    return song;
}
} // namespace

class TestDiscordController : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;
    QTemporaryDir m_sockets;
    int m_counter = 0;

    struct Fixture {
        MpvPlayer player;
        PlayQueueModel queue;
        std::unique_ptr<PlaybackController> controller;
        KSharedConfig::Ptr config;
        std::unique_ptr<DiscordController> discord;
    };

    QString newConfigPath() const
    {
        return m_config.filePath(QStringLiteral("rc%1").arg(m_counter));
    }

    std::unique_ptr<Fixture> makeFixture(const QString &path)
    {
        auto f = std::make_unique<Fixture>();
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!f->player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        f->controller = std::make_unique<PlaybackController>(&f->player, &f->queue);
        f->config = KSharedConfig::openConfig(path, KConfig::SimpleConfig);
        f->discord = std::make_unique<DiscordController>(f->controller.get(), f->config);
        f->discord->observer()->client()->setSocketDirectories({m_sockets.path()});
        f->discord->observer()->client()->setRetryDelaysMs({60});
        return f;
    }

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        QVERIFY(m_config.isValid());
        QVERIFY(m_sockets.isValid());
    }

    void init()
    {
        ++m_counter;
    }

    void defaultsAreOffAndEmpty()
    {
        auto f = makeFixture(newConfigPath());
        QVERIFY(!f->discord->enabled());
        QVERIFY(!f->discord->canEnable());
        QVERIFY(f->discord->applicationId().isEmpty());
        QCOMPARE(f->discord->largeImageKey(), QStringLiteral("araeplay"));
        QVERIFY(f->discord->smallImageKey().isEmpty());
        QCOMPARE(f->discord->playingDetails(), QStringLiteral("{title}"));
        QCOMPARE(f->discord->playingState(), QStringLiteral("{artist}"));
        QVERIFY(f->discord->showTimer());
        QCOMPARE(f->discord->timer(), 0);
        QCOMPARE(f->discord->connectionState(), static_cast<int>(State::Stopped));
    }

    void theSwitchNeedsAValidId()
    {
        auto f = makeFixture(newConfigPath());
        f->discord->setEnabled(true);
        QVERIFY(!f->discord->enabled());
        f->discord->setApplicationId(QStringLiteral("not a number"));
        f->discord->setEnabled(true);
        QVERIFY(!f->discord->enabled());
        f->discord->setApplicationId(QStringLiteral("  %1  ").arg(kId));
        QCOMPARE(f->discord->applicationId(), kId); // The spaces are gone.
        QVERIFY(f->discord->canEnable());
        f->discord->setEnabled(true);
        QVERIFY(f->discord->enabled());
        // An ID that is not valid switches the feature off.
        f->discord->setApplicationId(QStringLiteral("12"));
        QVERIFY(!f->discord->enabled());
        QCOMPARE(f->discord->connectionState(), static_cast<int>(State::Stopped));
    }

    void nothingConnectsWhileOff()
    {
        FakeDiscord server(m_sockets.path());
        QVERIFY(server.listen());
        auto f = makeFixture(newConfigPath());
        f->discord->setApplicationId(kId); // A valid ID, and the switch is still off.
        f->discord->setPlayingDetails(QStringLiteral("{title} {artist}"));
        f->discord->setTimer(2);
        QTest::qWait(300);
        QCOMPARE(server.connectionCount(), 0);
        QCOMPARE(f->discord->connectionState(), static_cast<int>(State::Stopped));
        f->discord->setEnabled(true);
        QTRY_COMPARE(f->discord->connectionState(), static_cast<int>(State::Connected));
        QCOMPARE(server.connectionCount(), 1);
        f->discord->setEnabled(false);
        QCOMPARE(f->discord->connectionState(), static_cast<int>(State::Stopped));
        QTest::qWait(200);
        QCOMPARE(server.connectionCount(), 1);
    }

    void statusFollowsTheConnection()
    {
        auto f = makeFixture(newConfigPath());
        QSignalSpy states(f->discord.get(), &DiscordController::connectionStateChanged);
        f->discord->setApplicationId(kId);
        f->discord->setEnabled(true);
        QCOMPARE(f->discord->connectionState(), static_cast<int>(State::NotFound));
        QVERIFY(!states.isEmpty());
        FakeDiscord server(m_sockets.path());
        QVERIFY(server.listen());
        QTRY_COMPARE(f->discord->connectionState(), static_cast<int>(State::Connected));
    }

    void settingsAreStoredAndRead()
    {
        const QString path = newConfigPath();
        {
            auto f = makeFixture(path);
            f->discord->setApplicationId(kId);
            f->discord->setEnabled(true);
            f->discord->setLargeImageKey(QStringLiteral("logo"));
            f->discord->setSmallImageKey(QStringLiteral("pause"));
            f->discord->setPlayingDetails(QStringLiteral("D {title}"));
            f->discord->setPlayingState(QStringLiteral("S {artist}"));
            f->discord->setPlayingLargeText(QStringLiteral("L {album}"));
            f->discord->setPausedDetails(QStringLiteral("PD"));
            f->discord->setPausedState(QStringLiteral("PS"));
            f->discord->setPausedLargeText(QStringLiteral("PL"));
            f->discord->setPausedSmallText(QStringLiteral("PM"));
            f->discord->setShowTimer(false);
            f->discord->setTimer(2);
            f->discord->setStatusDisplay(2);
        }
        KSharedConfig::openConfig(path, KConfig::SimpleConfig)->reparseConfiguration();
        auto g = makeFixture(path);
        QVERIFY(g->discord->enabled());
        QCOMPARE(g->discord->applicationId(), kId);
        QCOMPARE(g->discord->largeImageKey(), QStringLiteral("logo"));
        QCOMPARE(g->discord->smallImageKey(), QStringLiteral("pause"));
        QCOMPARE(g->discord->playingDetails(), QStringLiteral("D {title}"));
        QCOMPARE(g->discord->playingState(), QStringLiteral("S {artist}"));
        QCOMPARE(g->discord->playingLargeText(), QStringLiteral("L {album}"));
        QCOMPARE(g->discord->pausedDetails(), QStringLiteral("PD"));
        QCOMPARE(g->discord->pausedState(), QStringLiteral("PS"));
        QCOMPARE(g->discord->pausedLargeText(), QStringLiteral("PL"));
        QCOMPARE(g->discord->pausedSmallText(), QStringLiteral("PM"));
        QVERIFY(!g->discord->showTimer());
        QCOMPARE(g->discord->timer(), 2);
        QCOMPARE(g->discord->statusDisplay(), 2);
    }

    void aFileWithTheSwitchOnAndNoIdStaysOff()
    {
        const QString path = newConfigPath();
        {
            KConfigGroup group(KSharedConfig::openConfig(path, KConfig::SimpleConfig), QStringLiteral("Discord"));
            group.writeEntry("Enabled", true);
            group.config()->sync();
        }
        auto f = makeFixture(path);
        QVERIFY(!f->discord->enabled());
        QCOMPARE(f->discord->connectionState(), static_cast<int>(State::Stopped));
    }

    void valuesOutsideTheRangeAreCut()
    {
        auto f = makeFixture(newConfigPath());
        f->discord->setTimer(99);
        QCOMPARE(f->discord->timer(), 2);
        f->discord->setTimer(-3);
        QCOMPARE(f->discord->timer(), 0);
        f->discord->setStatusDisplay(17);
        QCOMPARE(f->discord->statusDisplay(), 2);
    }

    void previewKeepsThePlaceholdersWithoutAnySong()
    {
        auto f = makeFixture(newConfigPath());
        QCOMPARE(f->discord->preview(QStringLiteral("{title} - {artist}")), QStringLiteral("{title} - {artist}"));
        QCOMPARE(f->discord->preview(QStringLiteral("{unknown}")), QStringLiteral("{unknown}"));
        QVERIFY(f->discord->preview(QStringLiteral("  ")).isEmpty());
        QCOMPARE(f->discord->preview(QString(300, QLatin1Char('x'))).size(), 128);
    }

    void previewUsesTheLastSongOfTheQueue()
    {
        auto f = makeFixture(newConfigPath());
        QSignalSpy previewChanged(f->discord.get(), &DiscordController::previewChanged);
        f->controller->restore({makeSong(1), makeSong(2)}, 0, 0);
        QTRY_VERIFY(f->controller->hasSong());
        QVERIFY(previewChanged.count() > 0);
        const QString text = QStringLiteral("{title} / {artist} / {album} / {year} / {track} / {genre}");
        QCOMPARE(f->discord->preview(text), QStringLiteral("Song 1 / Artist 1 / Album 1 / 2001 / 1 / Genre 1"));

        // The preview follows the song.
        previewChanged.clear();
        f->controller->restore({makeSong(1), makeSong(2)}, 1, 0);
        QTRY_COMPARE(f->discord->preview(QStringLiteral("{title}")), QStringLiteral("Song 2"));
        QVERIFY(previewChanged.count() > 0);
    }

    void previewUsesTheDurationOfTheSong()
    {
        auto f = makeFixture(newConfigPath());
        f->controller->restore({makeSong(1)}, 0, 0);
        QTRY_VERIFY(f->controller->hasSong());
        QCOMPARE(f->discord->preview(QStringLiteral("{duration}")), QStringLiteral("1:01"));
        QCOMPARE(f->discord->preview(QStringLiteral("{speed}")), QStringLiteral("1x"));
    }

    void resetKeepsTheIdAndTheSwitch()
    {
        auto f = makeFixture(newConfigPath());
        f->discord->setApplicationId(kId);
        f->discord->setEnabled(true);
        f->discord->setPlayingDetails(QStringLiteral("x"));
        f->discord->setLargeImageKey(QStringLiteral("other"));
        f->discord->setShowTimer(false);
        QSignalSpy changed(f->discord.get(), &DiscordController::changed);
        f->discord->resetToDefaults();
        QVERIFY(!changed.isEmpty());
        QCOMPARE(f->discord->playingDetails(), QStringLiteral("{title}"));
        QCOMPARE(f->discord->largeImageKey(), QStringLiteral("araeplay"));
        QVERIFY(f->discord->showTimer());
        QCOMPARE(f->discord->applicationId(), kId);
        QVERIFY(f->discord->enabled());
    }

    void shutdownClearsAndDisconnects()
    {
        FakeDiscord server(m_sockets.path());
        QVERIFY(server.listen());
        auto f = makeFixture(newConfigPath());
        f->discord->setApplicationId(kId);
        f->discord->setEnabled(true);
        QTRY_COMPARE(f->discord->connectionState(), static_cast<int>(State::Connected));
        f->discord->shutdown();
        QCOMPARE(f->discord->connectionState(), static_cast<int>(State::Stopped));
    }
};

QTEST_GUILESS_MAIN(TestDiscordController)
#include "tst_discordcontroller.moc"
