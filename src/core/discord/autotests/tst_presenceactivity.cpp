// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/discord/presenceactivity.h"

#include <QJsonDocument>
#include <QTest>

using namespace Araeplay;

namespace
{
constexpr qint64 kNow = 1'700'000'000'000; // Unix time in milliseconds, a whole second.

PresenceSettings settings()
{
    PresenceSettings result;
    result.enabled = true;
    result.applicationId = QStringLiteral("700000000000000001");
    return result;
}

PresenceState state(PresenceState::Kind kind, qint64 positionMs = 0, double speed = 1.0)
{
    PresenceState result;
    result.kind = kind;
    result.track.title = QStringLiteral("Song One");
    result.track.artist = QStringLiteral("Artist One");
    result.track.album = QStringLiteral("Album One");
    result.track.durationMs = 240'000;
    result.positionMs = positionMs;
    result.speed = speed;
    return result;
}
} // namespace

class TestPresenceActivity : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void defaultsAreOffAndEmpty()
    {
        const PresenceSettings defaults;
        QVERIFY(!defaults.enabled);
        QVERIFY(defaults.applicationId.isEmpty());
        QVERIFY(!defaults.canEnable());
        QCOMPARE(defaults.largeImageKey, QStringLiteral("araeplay"));
        QVERIFY(defaults.smallImageKey.isEmpty());
    }

    void applicationIdNeedsDigitsOnly()
    {
        QVERIFY(!PresenceSettings::isValidApplicationId(QString()));
        QVERIFY(!PresenceSettings::isValidApplicationId(QStringLiteral("12345")));
        QVERIFY(!PresenceSettings::isValidApplicationId(QStringLiteral("70000000000000000a")));
        QVERIFY(!PresenceSettings::isValidApplicationId(QStringLiteral("700000000000000001 ")));
        QVERIFY(!PresenceSettings::isValidApplicationId(QStringLiteral("700000000000000001700")));
        QVERIFY(PresenceSettings::isValidApplicationId(QStringLiteral("700000000000000001")));
    }

    void stoppedClearsTheActivity()
    {
        QVERIFY(!buildActivity(settings(), state(PresenceState::Kind::Stopped), kNow));
    }

    void playingUsesThePlayingTemplates()
    {
        const auto activity = buildActivity(settings(), state(PresenceState::Kind::Playing), kNow);
        QVERIFY(activity);
        QCOMPARE(activity->details, QStringLiteral("Song One"));
        QCOMPARE(activity->state, QStringLiteral("Artist One"));
        QCOMPARE(activity->largeImage, QStringLiteral("araeplay"));
        QCOMPARE(activity->largeText, QStringLiteral("Album One"));
        QVERIFY(activity->smallImage.isEmpty());
    }

    void pausedUsesThePausedTemplatesAndHasNoTimer()
    {
        PresenceSettings paused = settings();
        paused.smallImageKey = QStringLiteral("pause");
        const auto activity = buildActivity(paused, state(PresenceState::Kind::Paused, 30'000), kNow);
        QVERIFY(activity);
        QCOMPARE(activity->state, QStringLiteral("Paused · Artist One"));
        QCOMPARE(activity->smallImage, QStringLiteral("pause"));
        QCOMPARE(activity->smallText, QStringLiteral("Paused"));
        QVERIFY(!activity->start);
        QVERIFY(!activity->end);
        QVERIFY(!activity->toJson().contains(QLatin1String("timestamps")));
    }

    void smallImageOnlyWhilePaused()
    {
        PresenceSettings withSmall = settings();
        withSmall.smallImageKey = QStringLiteral("pause");
        QVERIFY(buildActivity(withSmall, state(PresenceState::Kind::Playing), kNow)->smallImage.isEmpty());
        // Without a key no small image and no small text go out, also while paused.
        const auto noKey = buildActivity(settings(), state(PresenceState::Kind::Paused), kNow);
        QVERIFY(noKey->smallImage.isEmpty());
        QVERIFY(noKey->smallText.isEmpty());
        QVERIFY(!noKey->toJson().value(QLatin1String("assets")).toObject().contains(QLatin1String("small_text")));
    }

    void emptyTemplateOmitsTheField()
    {
        PresenceSettings custom = settings();
        custom.playing.state = QStringLiteral("{genre}"); // The song has no genre.
        const auto json = buildActivity(custom, state(PresenceState::Kind::Playing), kNow)->toJson();
        QVERIFY(!json.contains(QLatin1String("state")));
        QVERIFY(json.contains(QLatin1String("details")));
    }

    void emptyLargeImageKeyOmitsTheImageAndItsText()
    {
        PresenceSettings custom = settings();
        custom.largeImageKey.clear();
        const auto activity = buildActivity(custom, state(PresenceState::Kind::Playing), kNow);
        QVERIFY(activity->largeImage.isEmpty());
        QVERIFY(activity->largeText.isEmpty());
        QVERIFY(!activity->toJson().contains(QLatin1String("assets")));
    }

    void imageKeyThatIsAnAddressIsNeverSent()
    {
        for (const QString &key : {QStringLiteral("https://example.test/cover.png"),
                                   QStringLiteral("mp:external/abc"),
                                   QStringLiteral("a/b"),
                                   QStringLiteral("http://192.0.2.5:4533/rest/getCoverArt"),
                                   QStringLiteral("key with space")}) {
            PresenceSettings custom = settings();
            custom.largeImageKey = key;
            custom.smallImageKey = key;
            const auto playing = buildActivity(custom, state(PresenceState::Kind::Playing), kNow);
            const auto paused = buildActivity(custom, state(PresenceState::Kind::Paused), kNow);
            QVERIFY2(playing->largeImage.isEmpty(), qPrintable(key));
            QVERIFY2(paused->smallImage.isEmpty(), qPrintable(key));
        }
    }

    void activityJsonHasTypeListeningAndNoAddress()
    {
        PresenceSettings custom = settings();
        custom.smallImageKey = QStringLiteral("pause");
        const QByteArray text = QJsonDocument(buildActivity(custom, state(PresenceState::Kind::Paused), kNow)->toJson()).toJson();
        QCOMPARE(buildActivity(custom, state(PresenceState::Kind::Playing), kNow)->toJson().value(QLatin1String("type")).toInt(), 2);
        QVERIFY(!text.contains("http"));
        QVERIFY(!text.contains("://"));
    }

    void statusTextIsSentOnlyWhenItIsNotTheDefault()
    {
        PresenceSettings custom = settings();
        QVERIFY(!buildActivity(custom, state(PresenceState::Kind::Playing), kNow)->toJson().contains(QLatin1String("status_display_type")));
        custom.statusText = PresenceStatusText::Details;
        QCOMPARE(buildActivity(custom, state(PresenceState::Kind::Playing), kNow)->toJson().value(QLatin1String("status_display_type")).toInt(), 2);
        custom.statusText = PresenceStatusText::State;
        QCOMPARE(buildActivity(custom, state(PresenceState::Kind::Playing), kNow)->toJson().value(QLatin1String("status_display_type")).toInt(), 1);
    }

    void elapsedTimerStartsWherePositionWasZero()
    {
        const auto activity = buildActivity(settings(), state(PresenceState::Kind::Playing, 65'000), kNow);
        QCOMPARE(*activity->start, kNow / 1000 - 65);
        QVERIFY(!activity->end);
    }

    void remainingTimerEndsWhereTheSongEnds()
    {
        PresenceSettings custom = settings();
        custom.timer = PresenceTimer::Remaining;
        const auto activity = buildActivity(custom, state(PresenceState::Kind::Playing, 65'000), kNow);
        QCOMPARE(*activity->end, kNow / 1000 + 175);
        QVERIFY(!activity->start);
    }

    void barTimerHasBothTimes()
    {
        PresenceSettings custom = settings();
        custom.timer = PresenceTimer::Bar;
        const auto activity = buildActivity(custom, state(PresenceState::Kind::Playing, 65'000), kNow);
        QCOMPARE(*activity->start, kNow / 1000 - 65);
        QCOMPARE(*activity->end, kNow / 1000 + 175);
    }

    void doubleSpeedHalvesTheRealTime()
    {
        PresenceSettings custom = settings();
        custom.timer = PresenceTimer::Bar;
        // At 2x the position 80 s needs 40 s of real time. The remaining 160 s need 80 s.
        const auto activity = buildActivity(custom, state(PresenceState::Kind::Playing, 80'000, 2.0), kNow);
        QCOMPARE(*activity->start, kNow / 1000 - 40);
        QCOMPARE(*activity->end, kNow / 1000 + 80);
    }

    void slowSpeedStretchesTheRealTime()
    {
        PresenceSettings custom = settings();
        custom.timer = PresenceTimer::Bar;
        const auto activity = buildActivity(custom, state(PresenceState::Kind::Playing, 20'000, 0.5), kNow);
        QCOMPARE(*activity->start, kNow / 1000 - 40);
        QCOMPARE(*activity->end, kNow / 1000 + 440);
    }

    void seekMovesTheTimestamps()
    {
        const auto before = buildActivity(settings(), state(PresenceState::Kind::Playing, 10'000), kNow);
        const auto after = buildActivity(settings(), state(PresenceState::Kind::Playing, 100'000), kNow);
        QCOMPARE(*before->start - *after->start, 90);
    }

    void timerCanBeSwitchedOff()
    {
        PresenceSettings custom = settings();
        custom.showTimer = false;
        const auto activity = buildActivity(custom, state(PresenceState::Kind::Playing, 10'000), kNow);
        QVERIFY(!activity->start);
        QVERIFY(!activity->end);
        QVERIFY(!activity->toJson().contains(QLatin1String("timestamps")));
    }

    void unknownDurationHasNoEnd()
    {
        PresenceState noLength = state(PresenceState::Kind::Playing, 10'000);
        noLength.track.durationMs = 0;
        PresenceSettings custom = settings();
        custom.timer = PresenceTimer::Remaining;
        QVERIFY(!buildActivity(custom, noLength, kNow)->end);
        custom.timer = PresenceTimer::Bar;
        const auto bar = buildActivity(custom, noLength, kNow);
        QVERIFY(bar->start);
        QVERIFY(!bar->end);
    }

    void positionAfterTheEndGivesEndNow()
    {
        PresenceSettings custom = settings();
        custom.timer = PresenceTimer::Remaining;
        const auto activity = buildActivity(custom, state(PresenceState::Kind::Playing, 999'000), kNow);
        QCOMPARE(*activity->end, kNow / 1000);
    }

    void timestampsAreSecondsNotMilliseconds()
    {
        const auto activity = buildActivity(settings(), state(PresenceState::Kind::Playing), kNow);
        QVERIFY(*activity->start < 10'000'000'000);
    }

    void speedPlaceholderUsesTheSpeedOfTheState()
    {
        PresenceSettings custom = settings();
        custom.playing.state = QStringLiteral("{speed}");
        QCOMPARE(buildActivity(custom, state(PresenceState::Kind::Playing, 0, 1.5), kNow)->state, QStringLiteral("1.5x"));
    }
};

QTEST_APPLESS_MAIN(TestPresenceActivity)
#include "tst_presenceactivity.moc"
