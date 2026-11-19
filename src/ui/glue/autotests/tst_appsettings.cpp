// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/mpvplayer.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/playback.h"
#include "ui/glue/session.h"
#include "ui/glue/sortoptions.h"

#include <KLocalizedString>

#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>
#include <memory>

using namespace Araeplay;

/// A controller with a real player on the null audio output.
struct PlaybackParts {
    PlaybackParts()
    {
        MpvPlayer::Options options;
        options.audioOutput = QStringLiteral("null");
        QString error;
        if (!player.initialize(options, &error)) {
            qFatal("%s", qPrintable(error));
        }
        controller = std::make_unique<PlaybackController>(&player, &queue);
    }
    MpvPlayer player;
    PlayQueueModel queue;
    std::unique_ptr<PlaybackController> controller;
};

class TestAppSettings : public QObject
{
    Q_OBJECT

private:
    Testing::MemoryCredentialStore credentials;

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
    }

    void theMiniPlayerIsHiddenByDefaultAndItsStateIsStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(!settings.miniPlayerOpen());
            QVERIFY(!settings.miniPlayerKeepOnTop());
            QCOMPARE(settings.miniPlayerWidth(), 0);
            QVERIFY(!settings.miniPlayerHasPosition());

            QSignalSpy openSpy(&settings, &AppSettings::miniPlayerOpenChanged);
            QSignalSpy positionSpy(&settings, &AppSettings::miniPlayerPositionChanged);
            settings.setMiniPlayerOpen(true);
            settings.setMiniPlayerOpen(true);
            QCOMPARE(openSpy.size(), 1);
            settings.setMiniPlayerKeepOnTop(true);
            settings.setMiniPlayerWidth(480);
            settings.setMiniPlayerPosition(QPoint(0, 0));
            QVERIFY(settings.miniPlayerHasPosition());
            settings.setMiniPlayerPosition(QPoint(40, 25));
            settings.setMiniPlayerPosition(QPoint(40, 25));
            QCOMPARE(positionSpy.size(), 2);
        }
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.miniPlayerOpen());
            QVERIFY(settings.miniPlayerKeepOnTop());
            QCOMPARE(settings.miniPlayerWidth(), 480);
            QVERIFY(settings.miniPlayerHasPosition());
            QCOMPARE(settings.miniPlayerPosition(), QPoint(40, 25));

            // A width that is not valid gives "no width".
            settings.setMiniPlayerWidth(-5);
            QCOMPARE(settings.miniPlayerWidth(), 0);
            settings.setMiniPlayerOpen(false);
        }
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(!settings.miniPlayerOpen());
            QCOMPARE(settings.miniPlayerWidth(), 0);
        }
    }

    void closeToTrayIsOffByDefaultAndIsStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(!settings.closeToTray());
            settings.setCloseToTray(true);
        }
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.closeToTray());
        }
    }

    void artistImagesAreOffByDefaultAndAreStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(!settings.artistImages());
            QSignalSpy changed(&settings, &AppSettings::artistImagesChanged);
            settings.setArtistImages(true);
            settings.setArtistImages(true);
            QCOMPARE(changed.count(), 1);
        }
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.artistImages());
        }
    }

    void artistInfoIsOffByDefaultAndIsStoredAndIsIndependentOfTheImages()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(!settings.artistInfo());
            QSignalSpy changed(&settings, &AppSettings::artistInfoChanged);
            settings.setArtistInfo(true);
            settings.setArtistInfo(true);
            QCOMPARE(changed.count(), 1);
            // The two options are separate: the images stay off.
            QVERIFY(!settings.artistImages());
        }
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.artistInfo());
            QVERIFY(!settings.artistImages());
            settings.setArtistImages(true);
            settings.setArtistInfo(false);
        }
        AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
        QVERIFY(!settings.artistInfo());
        QVERIFY(settings.artistImages());
    }

    void dynamicThemeIsOffByDefaultAndIsStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(!settings.dynamicTheme());
            QSignalSpy changed(&settings, &AppSettings::dynamicThemeChanged);
            settings.setDynamicTheme(true);
            settings.setDynamicTheme(true);
            QCOMPARE(changed.count(), 1);
        }
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.dynamicTheme());
        }
    }

    void playbackKeepsItsDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        PlaybackParts parts;
        settings.bindPlayback(parts.controller.get());
        QCOMPARE(parts.controller->volume(), 100);
        QCOMPARE(parts.controller->speed(), 1.0);
        QCOMPARE(parts.controller->pitchCorrection(), true);
        QVERIFY(!parts.queue.shuffle());
        QCOMPARE(parts.queue.repeat(), PlayQueueModel::RepeatOff);
        QCOMPARE(parts.queue.modes()->shuffleStyle(), PlaybackModes::ShuffleRandom);
        QVERIFY(!parts.queue.modes()->autoContinue());
        QCOMPARE(parts.queue.modes()->repeatCount(), 1);
    }

    void remembersTheVolumeAndThePlayModes()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            PlaybackParts parts;
            settings.bindPlayback(parts.controller.get());
            parts.controller->setVolume(35);
            parts.queue.setShuffle(true);
            parts.queue.setRepeat(PlayQueueModel::RepeatAll);
            parts.queue.modes()->setShuffleStyle(PlaybackModes::ShuffleWeighted);
            parts.queue.modes()->setAutoContinue(true);
            parts.queue.modes()->setRepeatCount(3);
            parts.queue.modes()->setStopAfterCurrent(true);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        AppSettings settings(second);
        PlaybackParts parts;
        settings.bindPlayback(parts.controller.get());
        QCOMPARE(parts.controller->volume(), 35);
        QVERIFY(parts.queue.shuffle());
        QCOMPARE(parts.queue.repeat(), PlayQueueModel::RepeatAll);
        QCOMPARE(parts.queue.modes()->shuffleStyle(), PlaybackModes::ShuffleWeighted);
        QVERIFY(parts.queue.modes()->autoContinue());
        QCOMPARE(parts.queue.modes()->repeatCount(), 3);
        // The mode that stops once is not stored.
        QVERIFY(!parts.queue.modes()->stopAfterCurrent());
    }

    void remembersTheSpeedAndThePitchCorrection()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            PlaybackParts parts;
            settings.bindPlayback(parts.controller.get());
            parts.controller->setSpeed(1.35);
            parts.controller->setPitchCorrection(false);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        {
            AppSettings settings(second);
            PlaybackParts parts;
            settings.bindPlayback(parts.controller.get());
            QCOMPARE(parts.controller->speed(), 1.35);
            QCOMPARE(parts.controller->pitchCorrection(), false);
            QCOMPARE(parts.controller->engineSpeed(), 1.35);
        }
        // A value out of range goes to the nearest limit.
        KConfigGroup group(second, QStringLiteral("Playback"));
        group.writeEntry("Speed", 50.0);
        second->sync();
        AppSettings settings(second);
        PlaybackParts parts;
        settings.bindPlayback(parts.controller.get());
        QCOMPARE(parts.controller->speed(), 4.0);
    }

    void doesNotStoreRepeatOneAndIgnoresBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            PlaybackParts parts;
            settings.bindPlayback(parts.controller.get());
            parts.queue.setRepeat(PlayQueueModel::RepeatOne);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        {
            PlaybackParts parts;
            AppSettings settings(second);
            settings.bindPlayback(parts.controller.get());
            QCOMPARE(parts.queue.repeat(), PlayQueueModel::RepeatOff);
        }
        // Values that are out of range give the defaults or the nearest value.
        KConfigGroup group(second, QStringLiteral("Playback"));
        group.writeEntry("ShuffleStyle", 99);
        group.writeEntry("Volume", 250);
        group.writeEntry("RepeatCount", 0);
        second->sync();
        PlaybackParts parts;
        AppSettings settings(second);
        settings.bindPlayback(parts.controller.get());
        QCOMPARE(parts.queue.modes()->shuffleStyle(), PlaybackModes::ShuffleRandom);
        QCOMPARE(parts.controller->volume(), 100);
        QCOMPARE(parts.queue.modes()->repeatCount(), 1);
    }

    void equalizerKeepsItsDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        MpvPlayer player;
        Equalizer equalizer(&player);
        settings.bindEqualizer(&equalizer);
        QVERIFY(!equalizer.enabled());
        QVERIFY(equalizer.autoHeadroom());
        QCOMPARE(equalizer.preampDb(), 0.0);
        QCOMPARE(equalizer.currentPreset(), QStringLiteral("flat"));
        QVERIFY(equalizer.userPresets().isEmpty());
    }

    void remembersTheEqualizerAndItsPresets()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            MpvPlayer player;
            Equalizer equalizer(&player);
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            settings.bindEqualizer(&equalizer);
            equalizer.setEnabled(true);
            equalizer.setAutoHeadroom(false);
            equalizer.setPreampDb(-3.5);
            equalizer.setGain(0, 6.0);
            equalizer.setGain(9, -4.25);
            QVERIFY(equalizer.savePreset(QStringLiteral("Warm")));
            equalizer.applyPreset(QStringLiteral("rock"));
            QVERIFY(equalizer.savePreset(QStringLiteral("Names = with [odd] characters")));
            QVERIFY(equalizer.savePreset(QStringLiteral("To delete")));
            equalizer.deletePreset(QStringLiteral("user:To delete"));
            equalizer.setGain(4, 1.5);
            // The settings object writes the file when it ends.
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        MpvPlayer player;
        Equalizer equalizer(&player);
        AppSettings settings(second);
        settings.bindEqualizer(&equalizer);
        QVERIFY(equalizer.enabled());
        QVERIFY(!equalizer.autoHeadroom());
        QCOMPARE(equalizer.preampDb(), 0.0); // The preset "rock" has no preamp. It replaced the preamp.
        QCOMPARE(equalizer.gainsDb().at(0).toDouble(), 4.0);
        QCOMPARE(equalizer.gainsDb().at(4).toDouble(), 1.5);
        QCOMPARE(player.equalizer(), equalizer.settings());
        QCOMPARE(equalizer.userPresets().size(), 2);
        QCOMPARE(equalizer.userPresets().at(0).name, QStringLiteral("Warm"));
        QCOMPARE(equalizer.userPresets().at(0).preampDb, -3.5);
        QCOMPARE(equalizer.userPresets().at(0).gainsDb[0], 6.0);
        QCOMPARE(equalizer.userPresets().at(0).gainsDb[9], -4.25);
        QCOMPARE(equalizer.userPresets().at(1).name, QStringLiteral("Names = with [odd] characters"));
    }

    void equalizerIgnoresBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        KSharedConfig::Ptr config = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        KConfigGroup group(config, QStringLiteral("Equalizer"));
        group.writeEntry("Preamp", 99.0);
        group.writeEntry("Gains", QStringList{QStringLiteral("50"), QStringLiteral("-50"), QStringLiteral("x")});
        KConfigGroup bad = group.group(QStringLiteral("Preset0"));
        bad.writeEntry("Name", QStringLiteral("Flat")); // The name of a built-in preset.
        KConfigGroup unnamed = group.group(QStringLiteral("Preset1"));
        unnamed.writeEntry("Preamp", 1.0);
        KConfigGroup short1 = group.group(QStringLiteral("Preset2"));
        short1.writeEntry("Name", QStringLiteral("Short"));
        short1.writeEntry("Gains", QStringList{QStringLiteral("1")});
        config->sync();

        MpvPlayer player;
        Equalizer equalizer(&player);
        AppSettings settings(config);
        settings.bindEqualizer(&equalizer);
        QCOMPARE(equalizer.preampDb(), EqualizerSettings::kMaxPreampDb);
        // A list of the wrong length gives flat gains.
        QCOMPARE(equalizer.gainsDb().at(0).toDouble(), 0.0);
        // Only the preset with a usable name stays. Its list of the wrong length is flat.
        QCOMPARE(equalizer.userPresets().size(), 1);
        QCOMPARE(equalizer.userPresets().first().name, QStringLiteral("Short"));
        QCOMPARE(equalizer.userPresets().first().gainsDb[0], 0.0);
    }

    void offlineSettingsHaveDefaultsAndAreStored()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.offlineSettings().storageDirectory.isEmpty());
            QVERIFY(settings.offlineSettings().quality.isOriginal());
            QVERIFY(!settings.offlineSettings().storageChosen);

            QSignalSpy changed(&settings, &AppSettings::offlineSettingsChanged);
            OfflineSettings value;
            value.storageDirectory = QStringLiteral("/data/offline/");
            value.quality = *OfflineQuality::transcoded(192, QStringLiteral("opus"));
            value.storageChosen = true;
            settings.setOfflineSettings(value);
            QCOMPARE(changed.count(), 1);
            settings.setOfflineSettings(value); // The same value is no change.
            QCOMPARE(changed.count(), 1);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        AppSettings settings(second);
        const OfflineSettings stored = settings.offlineSettings();
        QCOMPARE(stored.storageDirectory, QStringLiteral("/data/offline"));
        QCOMPARE(stored.quality.key(), QStringLiteral("opus@192"));
        QVERIFY(stored.storageChosen);
    }

    void storedOfflineValuesThatAreNotValidGiveTheDefaults()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            KConfigGroup group(KSharedConfig::openConfig(file, KConfig::SimpleConfig), QStringLiteral("Offline"));
            group.writeEntry("StorageDirectory", QStringLiteral("relative/path"));
            group.writeEntry("Quality", QStringLiteral("mp3@7"));
            group.sync();
        }
        AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
        QVERIFY(settings.offlineSettings().storageDirectory.isEmpty());
        QVERIFY(settings.offlineSettings().quality.isOriginal());
    }

    void streamingKeepsTheOriginalFileByDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        Session session(dir.path(), dir.path(), &credentials);
        Playback playback(&session);
        settings.bindStreaming(&playback);
        QCOMPARE(playback.maxStreamBitRate(), 0);
        QCOMPARE(playback.crossfadeSeconds(), 0);
    }

    void remembersCrossfadeSecondsAndClampsBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Session session(dir.path(), dir.path(), &credentials);
            Playback playback(&session);
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            settings.bindStreaming(&playback);
            playback.setCrossfadeSeconds(7);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        {
            Session session(dir.path(), dir.path(), &credentials);
            Playback playback(&session);
            AppSettings settings(second);
            settings.bindStreaming(&playback);
            QCOMPARE(playback.crossfadeSeconds(), 7);
            QCOMPARE(KConfigGroup(second, QStringLiteral("Audio")).readEntry("CrossfadeSeconds", 0), 7);
        }
        KConfigGroup(second, QStringLiteral("Audio")).writeEntry("CrossfadeSeconds", 99);
        second->sync();
        {
            Session session(dir.path(), dir.path(), &credentials);
            Playback playback(&session);
            AppSettings settings(second);
            settings.bindStreaming(&playback);
            QCOMPARE(playback.crossfadeSeconds(), Playback::maxCrossfadeSeconds());
        }
    }

    void remembersTheMaximumStreamBitRate()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Session session(dir.path(), dir.path(), &credentials);
            Playback playback(&session);
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            settings.bindStreaming(&playback);
            playback.setMaxStreamBitRate(192);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        Session session(dir.path(), dir.path(), &credentials);
        Playback playback(&session);
        AppSettings settings(second);
        settings.bindStreaming(&playback);
        QCOMPARE(playback.maxStreamBitRate(), 192);
    }

    void aStoredBitRateThatIsNotAllowedGivesTheDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        KSharedConfig::Ptr config = KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig);
        KConfigGroup(config, QStringLiteral("Streaming")).writeEntry("MaxBitRate", 100);
        Session session(dir.path(), dir.path(), &credentials);
        Playback playback(&session);
        AppSettings settings(config);
        settings.bindStreaming(&playback);
        QCOMPARE(playback.maxStreamBitRate(), 0);
    }

    void replayGainKeepsItsDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        ReplayGain replayGain;
        settings.bindReplayGain(&replayGain);
        QCOMPARE(replayGain.settings(), ReplayGainSettings{});
        // The default is the mode "album in order, else track", with the prevention of clipping.
        QCOMPARE(replayGain.settings().mode, ReplayGainSettings::Mode::Auto);
        QVERIFY(replayGain.preventClipping());
    }

    void aStoredReplayGainModeStaysAsItIs()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        KSharedConfig::Ptr config = KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig);
        KConfigGroup(config, QStringLiteral("ReplayGain")).writeEntry("Mode", QStringLiteral("off"));
        config->sync();
        ReplayGain replayGain;
        AppSettings settings(config);
        settings.bindReplayGain(&replayGain);
        QCOMPARE(replayGain.settings().mode, ReplayGainSettings::Mode::Off);
    }

    void queueOptionsKeepTheirDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        Session session(dir.path(), dir.path(), &credentials);
        Playback playback(&session);
        settings.bindQueue(&playback);
        QVERIFY(playback.restoreQueue());
        QCOMPARE(playback.queueWriteInterval(), 15);
    }

    void remembersTheQueueOptions()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Session session(dir.path(), dir.path(), &credentials);
            Playback playback(&session);
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            settings.bindQueue(&playback);
            playback.setRestoreQueue(false);
            playback.setQueueWriteInterval(30);
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        Session session(dir.path(), dir.path(), &credentials);
        Playback playback(&session);
        AppSettings settings(second);
        settings.bindQueue(&playback);
        QVERIFY(!playback.restoreQueue());
        QCOMPARE(playback.queueWriteInterval(), 30);
    }

    void aStoredWriteIntervalThatIsNotAllowedGivesTheDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        KSharedConfig::Ptr config = KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig);
        KConfigGroup(config, QStringLiteral("Queue")).writeEntry("WriteInterval", 7);
        Session session(dir.path(), dir.path(), &credentials);
        Playback playback(&session);
        AppSettings settings(config);
        settings.bindQueue(&playback);
        QCOMPARE(playback.queueWriteInterval(), 15);
        playback.setQueueWriteInterval(0);
        QCOMPARE(playback.queueWriteInterval(), 15);
    }

    void everyPageGoesBackToItsDefaults()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            Session session(dir.path(), dir.path(), &credentials);
            Playback playback(&session);
            MpvPlayer::Options options;
            options.audioOutput = QStringLiteral("null");
            QVERIFY(playback.initialize(options));
            Scrobbler scrobbler(&session, &playback);
            LyricsController lyrics(&session, &playback);
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            settings.bindQueue(&playback);
            settings.bindStreaming(&playback);
            settings.bindReplayGain(playback.replayGain());
            settings.bindScrobbler(&scrobbler);
            settings.bindLyrics(&lyrics);
            QVERIFY(!lyrics.lookupOnLrclib());
            lyrics.setLookupOnLrclib(true);

            playback.setRestoreQueue(false);
            settings.setCloseToTray(true);
            settings.setArtistImages(true);
            settings.setArtistInfo(true);
            settings.setDynamicTheme(true);
            playback.setQueueWriteInterval(60);
            scrobbler.setEnabled(false);
            scrobbler.setPrivateMode(true);
            settings.setNotifyOnSongChange(false);
            settings.setNotifyGroupEvents(false);
            playback.setMaxStreamBitRate(128);
            playback.setCrossfadeSeconds(6);
            playback.replayGain()->setMode(0);
            playback.replayGain()->setPreampDb(3.0);

            // A page resets only its own options.
            settings.resetGeneral();
            QVERIFY(playback.restoreQueue());
            QVERIFY(!settings.closeToTray());
            QVERIFY(!settings.artistImages());
            QVERIFY(!settings.artistInfo());
            QVERIFY(!settings.dynamicTheme());
            QCOMPARE(playback.queueWriteInterval(), 60);
            QVERIFY(!scrobbler.isEnabled());
            QVERIFY(!settings.notifyOnSongChange());
            QCOMPARE(playback.maxStreamBitRate(), 128);
            QCOMPARE(playback.crossfadeSeconds(), 6);

            settings.resetPlayback();
            QVERIFY(settings.notifyOnSongChange());
            QVERIFY(settings.notifyGroupEvents());
            QCOMPARE(playback.queueWriteInterval(), 15);
            QVERIFY(scrobbler.isEnabled());
            QVERIFY(!scrobbler.isPrivateMode());
            QVERIFY(!lyrics.lookupOnLrclib());
            QCOMPARE(playback.maxStreamBitRate(), 128);
            QCOMPARE(playback.crossfadeSeconds(), 6);

            settings.resetAudio();
            QCOMPARE(playback.maxStreamBitRate(), 0);
            QCOMPARE(playback.crossfadeSeconds(), 0);
            QCOMPARE(playback.replayGain()->settings(), ReplayGainSettings{});
        }
        // The defaults are in the file too.
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        Session session(dir.path(), dir.path(), &credentials);
        Playback playback(&session);
        AppSettings settings(second);
        settings.bindQueue(&playback);
        settings.bindStreaming(&playback);
        QVERIFY(playback.restoreQueue());
        QCOMPARE(playback.queueWriteInterval(), 15);
        QCOMPARE(playback.maxStreamBitRate(), 0);
        QCOMPARE(playback.crossfadeSeconds(), 0);
    }

    void remembersReplayGain()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            ReplayGain replayGain;
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            settings.bindReplayGain(&replayGain);
            replayGain.setMode(static_cast<int>(ReplayGainSettings::Mode::Auto));
            replayGain.setPreampDb(-2.5);
            replayGain.setFallbackDb(-7.0);
            replayGain.setPreventClipping(false);
            // The settings object writes the file when it ends.
        }
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        ReplayGain replayGain;
        AppSettings settings(second);
        settings.bindReplayGain(&replayGain);
        QCOMPARE(replayGain.settings().mode, ReplayGainSettings::Mode::Auto);
        QCOMPARE(replayGain.preampDb(), -2.5);
        QCOMPARE(replayGain.fallbackDb(), -7.0);
        QVERIFY(!replayGain.preventClipping());
    }

    void replayGainIsWrittenAfterAShortDelay()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        ReplayGain replayGain;
        AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
        settings.bindReplayGain(&replayGain);
        replayGain.setMode(static_cast<int>(ReplayGainSettings::Mode::Album));
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        QTRY_VERIFY_WITH_TIMEOUT((second->reparseConfiguration(), KConfigGroup(second, QStringLiteral("ReplayGain")).readEntry("Mode", QString()) == QStringLiteral("album")), 5000);
    }

    void replayGainIgnoresBadValues()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        KSharedConfig::Ptr config = KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig);
        KConfigGroup group(config, QStringLiteral("ReplayGain"));
        group.writeEntry("Mode", QStringLiteral("loud"));
        group.writeEntry("Preamp", 99.0);
        group.writeEntry("Fallback", -99.0);
        config->sync();
        ReplayGain replayGain;
        AppSettings settings(config);
        settings.bindReplayGain(&replayGain);
        QCOMPARE(replayGain.settings().mode, ReplayGainSettings::Mode::Off);
        QCOMPARE(replayGain.preampDb(), ReplayGainSettings::kMaxPreampDb);
        QCOMPARE(replayGain.fallbackDb(), ReplayGainSettings::kMinFallbackDb);
    }

    void defaults()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        QVERIFY(!settings.sidePanelVisible());
        QVERIFY(settings.sidePanelModule().isEmpty());
    }

    void remembersTheSidePanel()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QSignalSpy visibleSpy(&settings, &AppSettings::sidePanelVisibleChanged);
            QSignalSpy moduleSpy(&settings, &AppSettings::sidePanelModuleChanged);
            settings.setSidePanelVisible(true);
            settings.setSidePanelVisible(true);
            settings.setSidePanelModule(QStringLiteral("nowplaying"));
            QSignalSpy widthSpy(&settings, &AppSettings::columnWidthChanged);
            QCOMPARE(settings.columnWidth(QStringLiteral("SidePanel")), 0);
            settings.setColumnWidth(QStringLiteral("SidePanel"), 420);
            settings.setColumnWidth(QStringLiteral("SidePanel"), 420);
            settings.setColumnWidth(QStringLiteral("Sidebar"), 300);
            settings.setColumnWidth(QStringLiteral("Sidebar"), -5);
            settings.setColumnWidth(QString(), 100);
            QCOMPARE(settings.columnWidth(QStringLiteral("Sidebar")), 0);
            QCOMPARE(widthSpy.size(), 3);
            QCOMPARE(visibleSpy.size(), 1);
            QCOMPARE(moduleSpy.size(), 1);
        }
        // Another object reads the file. The first object is gone, so only the file can hold the values.
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        AppSettings settings(second);
        QVERIFY(settings.sidePanelVisible());
        QCOMPARE(settings.sidePanelModule(), QStringLiteral("nowplaying"));
        QCOMPARE(settings.columnWidth(QStringLiteral("SidePanel")), 420);
        QCOMPARE(settings.columnWidth(QStringLiteral("Sidebar")), 0);
    }

    void theSortOrderOfEachKindOfListIsStoredAndIsEmptyByDefault()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        const QString file = dir.filePath(QStringLiteral("rc"));
        {
            AppSettings settings(KSharedConfig::openConfig(file, KConfig::SimpleConfig));
            QVERIFY(settings.albumsSort().isEmpty());
            QVERIFY(settings.artistsSort().isEmpty());
            QVERIFY(settings.songsSort().isEmpty());
            QVERIFY(settings.playlistsSort().isEmpty());
            QVERIFY(settings.historySort().isEmpty());
            QSignalSpy albums(&settings, &AppSettings::albumsSortChanged);
            QSignalSpy songs(&settings, &AppSettings::songsSortChanged);
            settings.setAlbumsSort(SortSpec{SortField::Year, true});
            settings.setAlbumsSort(SortSpec{SortField::Year, true});
            settings.setArtistsSort(SortSpec{SortField::Plays, false});
            settings.setSongsSort(SortSpec{SortField::Duration, true});
            settings.setPlaylistsSort(SortSpec{SortField::Changed, true});
            QSignalSpy history(&settings, &AppSettings::historySortChanged);
            settings.setHistorySort(SortSpec{SortField::Time, false});
            settings.setHistorySort(SortSpec{SortField::Time, false});
            QCOMPARE(history.size(), 1);
            QCOMPARE(albums.size(), 1);
            QCOMPARE(songs.size(), 1);
            // A change of one kind does not touch the others.
            QCOMPARE(settings.songsSort(), (SortSpec{SortField::Duration, true}));
            QCOMPARE(settings.albumsSort(), (SortSpec{SortField::Year, true}));
        }
        // Another object reads the file. The first object is gone, so only the file can hold the values.
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        AppSettings settings(second);
        QCOMPARE(settings.albumsSort(), (SortSpec{SortField::Year, true}));
        QCOMPARE(settings.artistsSort(), (SortSpec{SortField::Plays, false}));
        QCOMPARE(settings.songsSort(), (SortSpec{SortField::Duration, true}));
        QCOMPARE(settings.playlistsSort(), (SortSpec{SortField::Changed, true}));
        QCOMPARE(settings.historySort(), (SortSpec{SortField::Time, false}));
    }

    void everyFieldOfEveryContextHasAText()
    {
        for (const SortContext context : {SortContext::Albums, SortContext::ArtistAlbums, SortContext::Artists, SortContext::Songs, SortContext::AlbumSongs,
                                          SortContext::PlaylistSongs, SortContext::SearchSongs, SortContext::Playlists, SortContext::History}) {
            const QString name = sortContextName(context);
            QCOMPARE(SortOptions::fields(name), sortFields(context));
            for (const QString &field : SortOptions::fields(name)) {
                // A field without a text would show its own name.
                QVERIFY2(SortOptions::label(name, field) != field, qPrintable(name + QLatin1Char('/') + field));
            }
        }
        QCOMPARE(SortOptions::label(QStringLiteral("albumSongs"), SortField::Order), QStringLiteral("Album order"));
        QCOMPARE(SortOptions::label(QStringLiteral("playlistSongs"), SortField::Order), QStringLiteral("Playlist order"));
        QVERIFY(SortOptions::fields(QStringLiteral("nothing")).isEmpty());
        QCOMPARE(SortOptions::effective(QStringLiteral("albums"), SortSpec{SortField::Rating, true}), (SortSpec{SortField::Rating, true}));
        QCOMPARE(SortOptions::effective(QStringLiteral("artistAlbums"), SortSpec{}), (SortSpec{SortField::Year, true}));
        // The history shows the newest play first until the user chooses another order.
        QCOMPARE(SortOptions::effective(QStringLiteral("history"), SortSpec{}), (SortSpec{SortField::Time, true}));
        QCOMPARE(SortOptions::listName(QStringLiteral("history")), QStringLiteral("history"));
        QCOMPARE(SortOptions::label(QStringLiteral("history"), SortField::Time), QStringLiteral("Time"));
    }
};

QTEST_GUILESS_MAIN(TestAppSettings)
#include "tst_appsettings.moc"
