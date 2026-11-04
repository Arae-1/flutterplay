// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/playbackstate.h"

#include <QTest>

using Araeplay::PlaybackState;
using Araeplay::derivePlaybackState;

class TestPlaybackState : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void derive_data()
    {
        QTest::addColumn<bool>("fileLoaded");
        QTest::addColumn<bool>("loading");
        QTest::addColumn<bool>("paused");
        QTest::addColumn<PlaybackState>("expected");

        QTest::newRow("idle") << false << false << false << PlaybackState::Stopped;
        QTest::newRow("idle, pause property set") << false << false << true << PlaybackState::Stopped;
        QTest::newRow("loading") << false << true << false << PlaybackState::Loading;
        QTest::newRow("loading, held paused") << false << true << true << PlaybackState::Loading;
        QTest::newRow("playing") << true << false << false << PlaybackState::Playing;
        QTest::newRow("paused") << true << false << true << PlaybackState::Paused;
    }

    void derive()
    {
        QFETCH(bool, fileLoaded);
        QFETCH(bool, loading);
        QFETCH(bool, paused);
        QFETCH(PlaybackState, expected);
        QCOMPARE(derivePlaybackState(fileLoaded, loading, paused), expected);
    }
};

QTEST_APPLESS_MAIN(TestPlaybackState)
#include "tst_playbackstate.moc"
