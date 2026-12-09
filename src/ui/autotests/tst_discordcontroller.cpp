// SPDX-License-Identifier: GPL-3.0-or-later
// The port of src/ui/glue/autotests/tst_discordcontroller.cpp to the Rust object DiscordController (crate flutterplay_desktop, module discord).
// The sockets are in a temporary folder: no test talks to a real Discord. The case names are the names of tst_discordcontroller.cpp.
#include "flutterplay_desktop/src/discord.cxxqt.h"
#include "flutterplay_desktop/src/testing.cxx.h"
#include "testing/fakediscord.h"
#include "testing/metaobjectdump.h"
#include "ui/shim/discordparts.h"
#include "ui/shim/discordstore.h"

#include <KConfigGroup>
#include <KSharedConfig>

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
namespace State
{
constexpr int Stopped = 0;
constexpr int NotFound = 1;
constexpr int Connecting = 2;
constexpr int Connected = 3;
constexpr int Rejected = 4;
} // namespace State

namespace
{
constexpr int kWaitMs = 5'000;
const QString kId = QStringLiteral("700000000000000001");

void feedSong(int number, qint64 durationMs = 61'000, double speed = 1.0, bool playing = false, qint64 positionMs = 0)
{
    const std::string id = QStringLiteral("s%1").arg(number).toStdString();
    const std::string title = QStringLiteral("Song %1").arg(number).toStdString();
    const std::string artist = QStringLiteral("Artist %1").arg(number).toStdString();
    const std::string album = QStringLiteral("Album %1").arg(number).toStdString();
    const std::string genre = QStringLiteral("Genre %1").arg(number).toStdString();
    discord_feed_song(::rust::Str(id),
                      ::rust::Str(title),
                      ::rust::Str(artist),
                      ::rust::Str(album),
                      ::rust::Str(genre),
                      2000 + number,
                      number,
                      durationMs,
                      speed,
                      playing,
                      positionMs);
}
} // namespace

class TestDiscordControllerRs : public QObject
{
    Q_OBJECT

private:
    QTemporaryDir m_config;
    QTemporaryDir m_sockets;
    int m_counter = 0;

    struct Fixture {
        std::unique_ptr<QObject> owner = std::make_unique<QObject>();
        Rust::DiscordController *discord = nullptr;
    };

    QString newConfigPath() const
    {
        return m_config.filePath(QStringLiteral("rc%1").arg(m_counter));
    }

    std::unique_ptr<Fixture> makeFixture(const QString &path, bool configureSocketFirst = false)
    {
        auto f = std::make_unique<Fixture>();
        KSharedConfig::Ptr config = KSharedConfig::openConfig(path, KConfig::SimpleConfig);
        if (configureSocketFirst) {
            auto *discord = new Rust::DiscordController;
            discord->setParent(f->owner.get());
            discord->setSocketDirectory(m_sockets.path());
            discord->setRetryDelayMs(60);
            auto *file = new DiscordFile(std::move(config));
            QObject::connect(discord, &QObject::destroyed, [file]() {
                delete file;
            });
            discord->attach(file);
            f->discord = discord;
        } else {
            f->discord = Shim::makeDiscordController(std::move(config), f->owner.get());
            f->discord->setSocketDirectory(m_sockets.path());
            f->discord->setRetryDelayMs(60);
        }
        return f;
    }

private Q_SLOTS:
    void initTestCase()
    {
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
        QVERIFY(!f->discord->property("enabled").toBool());
        QVERIFY(!f->discord->property("canEnable").toBool());
        QVERIFY(f->discord->property("applicationId").toString().isEmpty());
        QCOMPARE(f->discord->property("largeImageKey").toString(), QStringLiteral("flutterplay"));
        QVERIFY(f->discord->property("smallImageKey").toString().isEmpty());
        QVERIFY(f->discord->property("showCoverArt").toBool());
        QCOMPARE(f->discord->property("playingDetails").toString(), QStringLiteral("{title}"));
        QCOMPARE(f->discord->property("playingState").toString(), QStringLiteral("{artist}"));
        QVERIFY(f->discord->property("showTimer").toBool());
        QCOMPARE(f->discord->property("timer").toInt(), 0);
        QCOMPARE(f->discord->property("connectionState").toInt(), static_cast<int>(State::Stopped));
    }

    void theSwitchNeedsAValidId()
    {
        auto f = makeFixture(newConfigPath());
        f->discord->setProperty("enabled", true);
        QVERIFY(!f->discord->property("enabled").toBool());
        f->discord->setProperty("applicationId", QStringLiteral("not a number"));
        f->discord->setProperty("enabled", true);
        QVERIFY(!f->discord->property("enabled").toBool());
        f->discord->setProperty("applicationId", QStringLiteral("  %1  ").arg(kId));
        QCOMPARE(f->discord->property("applicationId").toString(), kId); // The spaces are gone.
        QVERIFY(f->discord->property("canEnable").toBool());
        f->discord->setProperty("enabled", true);
        QVERIFY(f->discord->property("enabled").toBool());
        // An ID that is not valid switches the feature off.
        f->discord->setProperty("applicationId", QStringLiteral("12"));
        QVERIFY(!f->discord->property("enabled").toBool());
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->property("connectionState").toInt(), static_cast<int>(State::Stopped), kWaitMs);
    }

    void nothingConnectsWhileOff()
    {
        FakeDiscord server(m_sockets.path());
        QVERIFY(server.listen());
        auto f = makeFixture(newConfigPath());
        f->discord->setProperty("applicationId", kId); // A valid ID, and the switch is still off.
        f->discord->setProperty("playingDetails", QStringLiteral("{title} {artist}"));
        f->discord->setProperty("timer", 2);
        QTest::qWait(300);
        QCOMPARE(server.connectionCount(), 0);
        QCOMPARE(f->discord->property("connectionState").toInt(), static_cast<int>(State::Stopped));
        f->discord->setProperty("enabled", true);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->property("connectionState").toInt(), static_cast<int>(State::Connected), kWaitMs);
        QCOMPARE(server.connectionCount(), 1);
        f->discord->setProperty("enabled", false);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->property("connectionState").toInt(), static_cast<int>(State::Stopped), kWaitMs);
        QTest::qWait(200);
        QCOMPARE(server.connectionCount(), 1);
    }

    void statusFollowsTheConnection()
    {
        auto f = makeFixture(newConfigPath());
        QSignalSpy states(f->discord, SIGNAL(connectionStateChanged()));
        f->discord->setProperty("applicationId", kId);
        f->discord->setProperty("enabled", true);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->property("connectionState").toInt(), static_cast<int>(State::NotFound), kWaitMs);
        QVERIFY(!states.isEmpty());
        FakeDiscord server(m_sockets.path());
        QVERIFY(server.listen());
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->property("connectionState").toInt(), static_cast<int>(State::Connected), kWaitMs);
    }

    void settingsAreStoredAndRead()
    {
        const QString path = newConfigPath();
        {
            auto f = makeFixture(path);
            f->discord->setProperty("applicationId", kId);
            f->discord->setProperty("enabled", true);
            f->discord->setProperty("largeImageKey", QStringLiteral("logo"));
            f->discord->setProperty("smallImageKey", QStringLiteral("pause"));
            f->discord->setProperty("playingDetails", QStringLiteral("D {title}"));
            f->discord->setProperty("playingState", QStringLiteral("S {artist}"));
            f->discord->setProperty("playingLargeText", QStringLiteral("L {album}"));
            f->discord->setProperty("pausedDetails", QStringLiteral("PD"));
            f->discord->setProperty("pausedState", QStringLiteral("PS"));
            f->discord->setProperty("pausedLargeText", QStringLiteral("PL"));
            f->discord->setProperty("pausedSmallText", QStringLiteral("PM"));
            f->discord->setProperty("showCoverArt", false);
            f->discord->setProperty("showTimer", false);
            f->discord->setProperty("timer", 2);
            f->discord->setProperty("statusDisplay", 2);
        }
        KSharedConfig::openConfig(path, KConfig::SimpleConfig)->reparseConfiguration();
        auto g = makeFixture(path, true);
        QVERIFY(g->discord->property("enabled").toBool());
        QCOMPARE(g->discord->property("applicationId").toString(), kId);
        QCOMPARE(g->discord->property("largeImageKey").toString(), QStringLiteral("logo"));
        QCOMPARE(g->discord->property("smallImageKey").toString(), QStringLiteral("pause"));
        QCOMPARE(g->discord->property("playingDetails").toString(), QStringLiteral("D {title}"));
        QCOMPARE(g->discord->property("playingState").toString(), QStringLiteral("S {artist}"));
        QCOMPARE(g->discord->property("playingLargeText").toString(), QStringLiteral("L {album}"));
        QCOMPARE(g->discord->property("pausedDetails").toString(), QStringLiteral("PD"));
        QCOMPARE(g->discord->property("pausedState").toString(), QStringLiteral("PS"));
        QCOMPARE(g->discord->property("pausedLargeText").toString(), QStringLiteral("PL"));
        QCOMPARE(g->discord->property("pausedSmallText").toString(), QStringLiteral("PM"));
        QVERIFY(!g->discord->property("showCoverArt").toBool());
        QVERIFY(!g->discord->property("showTimer").toBool());
        QCOMPARE(g->discord->property("timer").toInt(), 2);
        QCOMPARE(g->discord->property("statusDisplay").toInt(), 2);
    }

    void aFileWithTheSwitchOnAndNoIdStaysOff()
    {
        const QString path = newConfigPath();
        {
            KConfigGroup group(KSharedConfig::openConfig(path, KConfig::SimpleConfig), QStringLiteral("Discord"));
            group.writeEntry("Enabled", true);
            group.config()->sync();
        }
        auto f = makeFixture(path, true);
        QVERIFY(!f->discord->property("enabled").toBool());
        QCOMPARE(f->discord->property("connectionState").toInt(), static_cast<int>(State::Stopped));
    }

    void valuesOutsideTheRangeAreCut()
    {
        auto f = makeFixture(newConfigPath());
        f->discord->setProperty("timer", 99);
        QCOMPARE(f->discord->property("timer").toInt(), 2);
        f->discord->setProperty("timer", -3);
        QCOMPARE(f->discord->property("timer").toInt(), 0);
        f->discord->setProperty("statusDisplay", 17);
        QCOMPARE(f->discord->property("statusDisplay").toInt(), 2);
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
        QSignalSpy previewChanged(f->discord, SIGNAL(previewChanged()));
        feedSong(1);
        QTRY_VERIFY_WITH_TIMEOUT(previewChanged.count() > 0, kWaitMs);
        const QString text = QStringLiteral("{title} / {artist} / {album} / {year} / {track} / {genre}");
        QCOMPARE(f->discord->preview(text), QStringLiteral("Song 1 / Artist 1 / Album 1 / 2001 / 1 / Genre 1"));

        // The preview follows the song.
        previewChanged.clear();
        feedSong(2);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->preview(QStringLiteral("{title}")), QStringLiteral("Song 2"), kWaitMs);
        QVERIFY(previewChanged.count() > 0);
    }

    void previewUsesTheDurationOfTheSong()
    {
        auto f = makeFixture(newConfigPath());
        feedSong(1);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->preview(QStringLiteral("{duration}")), QStringLiteral("1:01"), kWaitMs);
        QCOMPARE(f->discord->preview(QStringLiteral("{speed}")), QStringLiteral("1x"));
        discord_feed_event(::rust::Str("engineSpeedChanged"), 1.5);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->preview(QStringLiteral("{speed}")), QStringLiteral("1.5x"), kWaitMs);
    }

    void resetKeepsTheIdAndTheSwitch()
    {
        auto f = makeFixture(newConfigPath());
        f->discord->setProperty("applicationId", kId);
        f->discord->setProperty("enabled", true);
        f->discord->setProperty("playingDetails", QStringLiteral("x"));
        f->discord->setProperty("largeImageKey", QStringLiteral("other"));
        f->discord->setProperty("showCoverArt", false);
        f->discord->setProperty("showTimer", false);
        QSignalSpy changed(f->discord, SIGNAL(changed()));
        f->discord->resetToDefaults();
        QVERIFY(!changed.isEmpty());
        QCOMPARE(f->discord->property("playingDetails").toString(), QStringLiteral("{title}"));
        QCOMPARE(f->discord->property("largeImageKey").toString(), QStringLiteral("flutterplay"));
        QVERIFY(f->discord->property("showCoverArt").toBool());
        QVERIFY(f->discord->property("showTimer").toBool());
        QCOMPARE(f->discord->property("applicationId").toString(), kId);
        QVERIFY(f->discord->property("enabled").toBool());
    }

    void shutdownClearsAndDisconnects()
    {
        FakeDiscord server(m_sockets.path());
        QVERIFY(server.listen());
        auto f = makeFixture(newConfigPath());
        f->discord->setProperty("applicationId", kId);
        f->discord->setProperty("enabled", true);
        QTRY_COMPARE_WITH_TIMEOUT(f->discord->property("connectionState").toInt(), static_cast<int>(State::Connected), kWaitMs);
        feedSong(1, 61'000, 1.0, true, 0);
        discord_feed_event(::rust::Str("playBegan"), 0.0);
        QTRY_VERIFY_WITH_TIMEOUT(!server.commands().isEmpty(), kWaitMs);
        f->discord->shutdown();
        QCOMPARE(f->discord->property("connectionState").toInt(), static_cast<int>(State::Stopped));
    }

    /// The Rust object keeps the contract of the C++ class (DiscordController.json).
    void theContractOfDiscordControllerStaysTheSame()
    {
        QFile file(QStringLiteral(FLUTTERPLAY_CONTRACT_DIR "/DiscordController.json"));
        QVERIFY2(file.open(QIODevice::ReadOnly), "DiscordController.json");
        QJsonObject golden = QJsonDocument::fromJson(file.readAll()).object();
        golden.remove(QStringLiteral("qml"));
        const QByteArray actualText = QJsonDocument(dumpContract(Rust::DiscordController::staticMetaObject)).toJson();
        const QByteArray goldenText = QJsonDocument(golden).toJson();
        QCOMPARE(QString::fromUtf8(actualText).split(QLatin1Char('\n')), QString::fromUtf8(goldenText).split(QLatin1Char('\n')));
    }
};

QTEST_GUILESS_MAIN(TestDiscordControllerRs)
#include "tst_discordcontroller.moc"
