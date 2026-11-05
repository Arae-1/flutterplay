// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/mpvplayer.h"
#include "ui/glue/appsettings.h"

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

private Q_SLOTS:
    void initTestCase()
    {
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
    }

    void playbackKeepsItsDefaultsWithoutAFile()
    {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        AppSettings settings(KSharedConfig::openConfig(dir.filePath(QStringLiteral("rc")), KConfig::SimpleConfig));
        PlaybackParts parts;
        settings.bindPlayback(parts.controller.get());
        QCOMPARE(parts.controller->volume(), 100);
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
            QCOMPARE(visibleSpy.size(), 1);
            QCOMPARE(moduleSpy.size(), 1);
        }
        // Another object reads the file. The first object is gone, so only the file can hold the values.
        KSharedConfig::Ptr second = KSharedConfig::openConfig(file, KConfig::SimpleConfig);
        second->reparseConfiguration();
        AppSettings settings(second);
        QVERIFY(settings.sidePanelVisible());
        QCOMPARE(settings.sidePanelModule(), QStringLiteral("nowplaying"));
    }
};

QTEST_GUILESS_MAIN(TestAppSettings)
#include "tst_appsettings.moc"
