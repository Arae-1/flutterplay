// SPDX-License-Identifier: GPL-3.0-or-later
// Cross test of the settings file. KConfig (through AppSettings and AppShortcuts) and the Rust crate araeplay_settings
// read and write the same file. The golden files are in rust/crates/araeplay-settings/tests/golden.
// The test uses a temporary XDG_CONFIG_HOME. It never touches the real settings file.
#include "core/player/mpvplayer.h"
#include "testing/memorycredentialstore.h"
#include "ui/glue/appsettings.h"
#include "ui/glue/appshortcuts.h"
#include "ui/glue/lyricscontroller.h"
#include "ui/glue/playback.h"
#include "ui/glue/replaygain.h"
#include "ui/glue/scrobbler.h"
#include "ui/glue/session.h"

#include <KConfig>
#include <KConfigGroup>
#include <KLocalizedString>
#include <KSharedConfig>

#include <QByteArray>
#include <QFile>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>

#include <clocale>

using namespace Araeplay;

namespace
{
/// The name of the settings file of the application.
const QString kFileName = QStringLiteral("araeplayrc");
/// The group of the escape cases (see the writer of kconfigWritesTheGoldenFile).
const QString kEscapesGroup = QStringLiteral("Escapes");
/// The file that KConfig writes after the writer below sets every key type.
const QString kKConfigWritten = QStringLiteral("kconfig_cpp_written.ini");
/// The file that the Rust crate writes for the same values (its test writes it with ARAEPLAY_WRITE_GOLDEN=1).
const QString kRustWritten = QStringLiteral("rust_written.ini");

QByteArray readFile(const QString &path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        return {};
    }
    return file.readAll();
}

/// The scrobbler and the lyrics need the controller of the playback, which exists after initialize().
/// The player uses the null audio output.
void initializePlayback(Playback &playback)
{
    MpvPlayer::Options options;
    options.audioOutput = QStringLiteral("null");
    QString error;
    QVERIFY2(playback.initialize(options, &error), qPrintable(error));
}

bool writeGoldenRequested()
{
    return qEnvironmentVariableIsSet("ARAEPLAY_WRITE_GOLDEN");
}
} // namespace

class TestSettingsGolden : public QObject
{
    Q_OBJECT

private:
    /// The home of the settings file. It is the temporary XDG_CONFIG_HOME of the whole test.
    QTemporaryDir m_configHome;
    Testing::MemoryCredentialStore m_credentials;

    QString settingsPath() const
    {
        return m_configHome.filePath(kFileName);
    }

    KSharedConfig::Ptr config() const
    {
        return KSharedConfig::openConfig(kFileName, KConfig::NoGlobals);
    }

    QString goldenPath(const QString &name) const
    {
        return QStringLiteral(ARAEPLAY_SETTINGS_GOLDEN_DIR) + QLatin1Char('/') + name;
    }

private Q_SLOTS:
    void initTestCase()
    {
        QVERIFY(m_configHome.isValid());
        qputenv("XDG_CONFIG_HOME", m_configHome.path().toUtf8());
        QVERIFY(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation).startsWith(m_configHome.path()));
        std::setlocale(LC_NUMERIC, "C"); // mpv needs the numeric locale "C".
        KLocalizedString::setApplicationDomain("araeplay");
    }

    /// KConfig writes every key type that the settings write. The file must be the golden file (the same bytes).
    void kconfigWritesTheGoldenFile()
    {
        QTemporaryDir data;
        QVERIFY(data.isValid());
        {
            MpvPlayer player;
            Session session(data.path(), data.path(), &m_credentials);
            Playback playback(&session);
            initializePlayback(playback);
            Scrobbler scrobbler(&session, &playback);
            LyricsController lyrics(&session, &playback);
            Equalizer equalizer(&player);
            ReplayGain replayGain;

            AppSettings settings(config());
            settings.setSidePanelVisible(true);
            settings.setSidePanelModule(QStringLiteral("queue"));
            settings.setQueueClockTimes(true);
            settings.setCloseToTray(true);
            settings.setArtistImages(true);
            settings.setArtistInfo(false);
            settings.setDynamicTheme(true);
            settings.setNotifyOnSongChange(false);
            settings.setNotifyGroupEvents(true);
            SortSpec albums;
            albums.field = QStringLiteral("name");
            albums.descending = true;
            settings.setAlbumsSort(albums);
            settings.setMiniPlayerOpen(true);
            settings.setMiniPlayerKeepOnTop(true);
            settings.setMiniPlayerWidth(320);
            settings.setMiniPlayerPosition(QPoint(40, 60));
            settings.setColumnWidth(QStringLiteral("Title"), 240);
            OfflineSettings offline;
            offline.storageDirectory = QStringLiteral("/data/music cache");
            offline.storageChosen = true;
            settings.setOfflineSettings(offline);
            settings.setManualOffline(true);

            settings.bindEqualizer(&equalizer);
            equalizer.setEnabled(true);
            equalizer.setAutoHeadroom(false);
            equalizer.setPreampDb(0.1);
            equalizer.setGain(0, 1.5);
            QVERIFY(equalizer.savePreset(QStringLiteral("Warm")));
            equalizer.setPreampDb(-3.5);
            equalizer.setGain(0, 1.5);
            equalizer.setGain(9, -2.25);
            QVERIFY(equalizer.savePreset(QStringLiteral("Names = with [odd] characters")));

            settings.bindReplayGain(&replayGain);
            ReplayGainSettings gain;
            gain.mode = ReplayGainSettings::Mode::Track;
            gain.preampDb = 1.5;
            gain.fallbackDb = -0.1;
            gain.preventClipping = false;
            replayGain.setSettings(gain);

            settings.bindScrobbler(&scrobbler);
            scrobbler.setEnabled(false);
            scrobbler.setPrivateMode(true);

            settings.bindLyrics(&lyrics);
            lyrics.setLookupOnLrclib(true);

            settings.bindStreaming(&playback);
            playback.setMaxStreamBitRate(128);
            playback.setCrossfadeSeconds(3);

            settings.bindQueue(&playback);
            playback.setRestoreQueue(false);
            playback.setQueueWriteInterval(30);

            AppShortcuts shortcuts(config());
            shortcuts.setShortcut(QStringLiteral("playPause"), QStringLiteral("Ctrl+Space"));
        }
        // The escape cases: values, keys, group names, lists, and doubles. KConfig writes them, and the Rust crate must match.
        KConfigGroup escapes(config(), kEscapesGroup);
        escapes.writeEntry(QStringLiteral("lead"), QStringLiteral(" a "));
        escapes.writeEntry(QStringLiteral("tab"), QStringLiteral("a\tb"));
        escapes.writeEntry(QStringLiteral("eq"), QStringLiteral("x=y"));
        escapes.writeEntry(QStringLiteral("bs"), QStringLiteral("a\\b"));
        escapes.writeEntry(QStringLiteral("list"), QStringList{QStringLiteral("a,b"), QStringLiteral("c\\d"), QString()});
        escapes.writeEntry(QStringLiteral("small"), 0.0001);
        escapes.writeEntry(QStringLiteral("odd"), 0.1 + 0.2);
        escapes.writeEntry(QStringLiteral(" k "), QStringLiteral("v"));
        escapes.writeEntry(QStringLiteral("[k]"), QStringLiteral("v"));
        escapes.writeEntry(QStringLiteral("a=b"), QStringLiteral("v"));
        config()->sync();

        const QByteArray written = readFile(settingsPath());
        QVERIFY(!written.isEmpty());
        if (writeGoldenRequested()) {
            QFile golden(goldenPath(kKConfigWritten));
            QVERIFY(golden.open(QIODevice::WriteOnly | QIODevice::Truncate));
            QCOMPARE(golden.write(written), written.size());
            return;
        }
        QCOMPARE(written, readFile(goldenPath(kKConfigWritten)));
    }

    /// KConfig and AppSettings read the file that the Rust crate wrote.
    void kconfigReadsTheRustFile()
    {
        QFile::remove(settingsPath());
        QVERIFY(QFile::copy(goldenPath(kRustWritten), settingsPath()));
        config()->reparseConfiguration();

        QTemporaryDir data;
        QVERIFY(data.isValid());
        MpvPlayer player;
        Session session(data.path(), data.path(), &m_credentials);
        Playback playback(&session);
        initializePlayback(playback);
        Equalizer equalizer(&player);
        ReplayGain replayGain;

        AppSettings settings(config());
        QVERIFY(settings.sidePanelVisible());
        QCOMPARE(settings.sidePanelModule(), QStringLiteral("queue"));
        QVERIFY(settings.queueClockTimes());
        QVERIFY(settings.closeToTray());
        QVERIFY(settings.artistImages());
        QVERIFY(!settings.artistInfo());
        QVERIFY(settings.dynamicTheme());
        QVERIFY(!settings.notifyOnSongChange());
        QVERIFY(settings.notifyGroupEvents());
        QCOMPARE(settings.albumsSort().field, QStringLiteral("name"));
        QVERIFY(settings.albumsSort().descending);
        QVERIFY(settings.miniPlayerOpen());
        QVERIFY(settings.miniPlayerKeepOnTop());
        QCOMPARE(settings.miniPlayerWidth(), 320);
        QCOMPARE(settings.miniPlayerPosition(), QPoint(40, 60));
        QVERIFY(settings.miniPlayerHasPosition());
        QCOMPARE(settings.columnWidth(QStringLiteral("Title")), 240);
        QCOMPARE(settings.offlineSettings().storageDirectory, QStringLiteral("/data/music cache"));
        QVERIFY(settings.offlineSettings().storageChosen);
        QVERIFY(settings.manualOffline());

        settings.bindEqualizer(&equalizer);
        QVERIFY(equalizer.enabled());
        QVERIFY(!equalizer.settings().autoHeadroom);
        QCOMPARE(equalizer.settings().preampDb, -3.5);
        QCOMPARE(equalizer.settings().gainsDb[0], 1.5);
        QCOMPARE(equalizer.settings().gainsDb[9], -2.25);
        const QList<EqualizerPreset> &presets = equalizer.userPresets();
        QCOMPARE(presets.size(), qsizetype(2));
        QCOMPARE(presets[0].name, QStringLiteral("Warm"));
        QCOMPARE(presets[0].preampDb, 0.1);
        QCOMPARE(presets[0].gainsDb[0], 1.5);
        QCOMPARE(presets[1].name, QStringLiteral("Names = with [odd] characters"));
        QCOMPARE(presets[1].preampDb, -3.5);
        QCOMPARE(presets[1].gainsDb[9], -2.25);

        settings.bindReplayGain(&replayGain);
        QCOMPARE(replayGain.settings().mode, ReplayGainSettings::Mode::Track);
        QCOMPARE(replayGain.settings().preampDb, 1.5);
        QCOMPARE(replayGain.settings().fallbackDb, -0.1);
        QVERIFY(!replayGain.settings().preventClipping);

        Scrobbler scrobbler(&session, &playback);
        settings.bindScrobbler(&scrobbler);
        QVERIFY(!scrobbler.isEnabled());
        QVERIFY(scrobbler.isPrivateMode());

        LyricsController lyrics(&session, &playback);
        settings.bindLyrics(&lyrics);
        QVERIFY(lyrics.lookupOnLrclib());

        settings.bindStreaming(&playback);
        QCOMPARE(playback.maxStreamBitRate(), 128);
        QCOMPARE(playback.crossfadeSeconds(), 3);

        settings.bindQueue(&playback);
        QVERIFY(!playback.restoreQueue());
        QCOMPARE(playback.queueWriteInterval(), 30);

        AppShortcuts shortcuts(config());
        QCOMPARE(shortcuts.sequence(QStringLiteral("playPause")), QStringLiteral("Ctrl+Space"));

        KConfigGroup escapes(config(), kEscapesGroup);
        QCOMPARE(escapes.readEntry(QStringLiteral("lead"), QString()), QStringLiteral(" a "));
        QCOMPARE(escapes.readEntry(QStringLiteral("tab"), QString()), QStringLiteral("a\tb"));
        QCOMPARE(escapes.readEntry(QStringLiteral("eq"), QString()), QStringLiteral("x=y"));
        QCOMPARE(escapes.readEntry(QStringLiteral("bs"), QString()), QStringLiteral("a\\b"));
        QCOMPARE(escapes.readEntry(QStringLiteral("list"), QStringList()),
                 (QStringList{QStringLiteral("a,b"), QStringLiteral("c\\d"), QString()}));
        QCOMPARE(escapes.readEntry(QStringLiteral("small"), 0.0), 0.0001);
        QCOMPARE(escapes.readEntry(QStringLiteral("odd"), 0.0), 0.1 + 0.2);
        QCOMPARE(escapes.readEntry(QStringLiteral(" k "), QString()), QStringLiteral("v"));
        QCOMPARE(escapes.readEntry(QStringLiteral("[k]"), QString()), QStringLiteral("v"));
        QCOMPARE(escapes.readEntry(QStringLiteral("a=b"), QString()), QStringLiteral("v"));
    }
};

QTEST_MAIN(TestSettingsGolden)
#include "tst_settingsgolden.moc"
