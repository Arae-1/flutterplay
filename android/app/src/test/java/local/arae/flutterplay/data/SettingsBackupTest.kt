// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import local.arae.flutterplay.core.SortOrder
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.ui.home.HomeSection
import local.arae.flutterplay.ui.theme.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SettingsBackupTest {

    @Test
    fun roundTripPreservesAllSettings() {
        val original = AppSettings(
            themeMode = ThemeMode.Dark,
            pureBlack = true,
            colorSource = ColorSourceKind.Seed,
            seedArgb = 0xFF112233.toInt(),
            tabs = AppSettings.defaultTabs().reversed(),
            homeColumns = 4,
            homeTiles = AppSettings.defaultTiles().reversed(),
            homeSections = HomeSection.entries.reversed().map { Choice(it, it != HomeSection.RandomAlbums) },
            progressFill = false,
            chips = ChipSettings(format = false, output = true, speed = false, sleep = true),
            wifi = StreamQuality(320, TranscodeFormat.Mp3),
            mobile = StreamQuality(96, TranscodeFormat.Opus),
            cacheLimitMib = 512,
            audioCacheLimitMib = 1024,
            notificationAsked = true,
            offlineStorageDir = "/storage/emulated/0/Music",
            offlineProbeIntervalSeconds = 60,
            downloadWifiOnly = false,
            downloadLimitGib = 10,
            downloadFormat = DownloadFormat.Aac,
            downloadBitRate = 256,
            manualOffline = true,
            replayGain = ReplayGainSettings(ReplayGainMode.Album, preampDb = 3.5f, fallbackDb = -2f, preventClipping = false),
            lookupOnLrclib = true,
            scrobbleEnabled = false,
            privateMode = true,
            playModes = PlayModeSettings(ShuffleStyle.Weighted, repeatCount = 5, autoContinue = true, pitchCorrection = false),
            crossfadeSeconds = 6,
            equalizer = EqualizerSettings(
                enabled = true,
                autoHeadroom = false,
                preampDb = 2.5f,
                gainsDb = listOf(1f, -1.5f, 0f, 3f, -2f, 4f, 0.5f, -0.5f, 2f, 1.5f),
            ),
            equalizerUserPresets = listOf(
                EqualizerUserPreset(
                    id = "user:warm",
                    name = "Warm \"Night\"\nMix",
                    preampDb = -1f,
                    gainsDb = listOf(2f, 1.5f, 1f, 0f, -1f, -1.5f, 0f, 1f, 2f, 2.5f),
                ),
            ),
            showArtistInfo = true,
            showArtistImages = false,
            queueClockTimes = true,
            restoreQueue = false,
            queueWriteIntervalSeconds = 30,
            notificationAction = NotificationAction.Favourite,
            sortOrders = mapOf(
                SortScope.ALBUMS to SortOrder("year", descending = true),
                SortScope.SONGS to SortOrder("title", descending = false),
            ),
            visualiser = VisualiserSettings(
                enabled = true,
                style = VisualiserStyle.MirroredBars,
                coverPlacement = CoverVisualiserPlacement.BehindArt,
                showInSheetBackdrop = false,
                showInStrip = true,
                showInMiniPlayer = true,
                backdropOpacity = 0.4f,
                barCount = 48,
                barGap = 0.2f,
                cornerRadius = 0.4f,
                peakHold = true,
                peakHoldMs = 600,
                peakFallSpeed = 1.2f,
                symmetry = VisualiserSymmetry.EdgesIn,
                idleStyle = VisualiserIdleStyle.Hidden,
                waveformSmooth = false,
                glow = true,
                opacity = 0.9f,
                stripHeightDp = 40,
                colourMode = VisualiserColourMode.CustomGradient,
                gradientMode = VisualiserGradientMode.Horizontal,
                customColourArgb = 0xFFAA1122.toInt(),
                midColourArgb = 0xFFBB3344.toInt(),
                secondColourArgb = 0xFFCC5566.toInt(),
                useThreeStop = true,
                verticalFade = true,
                enforceContrast = false,
                sensitivityDb = 6f,
                frequencyTiltDb = 4.5f,
                attackMs = 35,
                releaseMs = 280,
                syncOffsetMs = 120,
                highRefresh = false,
                customPresets = listOf(
                    VisualiserPreset.fromSettings("night", "Night Glow", VisualiserSettings(style = VisualiserStyle.SmoothWave, glow = true)),
                ),
            ),
        )

        val json = original.toBackupJson()
        assertFalse(json.contains("\"notificationAsked\""))
        assertFalse(json.contains("\"offlineStorageDir\""))
        val parsed = parseSettingsBackup(json)
        assertTrue(parsed is SettingsRestoreResult.Success)
        assertEquals(
            original.copy(notificationAsked = false, offlineStorageDir = ""),
            (parsed as SettingsRestoreResult.Success).settings,
        )
    }

    @Test
    fun invalidJsonReturnsError() {
        val result = parseSettingsBackup("{not valid json")
        assertEquals(SettingsRestoreResult.Error(SettingsRestoreError.InvalidJson), result)
    }

    @Test
    fun nonObjectRootReturnsInvalidJson() {
        val result = parseSettingsBackup("[1, 2, 3]")
        assertEquals(SettingsRestoreResult.Error(SettingsRestoreError.InvalidJson), result)
    }

    @Test
    fun unsupportedVersionReturnsError() {
        val result = parseSettingsBackup("""{"version": 99, "settings": {}}""")
        assertEquals(SettingsRestoreResult.Error(SettingsRestoreError.UnsupportedVersion), result)
    }

    @Test
    fun missingSettingsObjectReturnsError() {
        val result = parseSettingsBackup("""{"version": 1}""")
        assertEquals(SettingsRestoreResult.Error(SettingsRestoreError.MissingSettings), result)
    }

    @Test
    fun outOfRangeValuesAreClampedOrDefaulted() {
        val json = """
            {
              "version": 1,
              "settings": {
                "themeMode": "Neon",
                "notificationAction": "UnknownAction",
                "homeColumns": 99,
                "crossfadeSeconds": 100,
                "replayGain": {
                  "mode": "Album",
                  "preampDb": 50.0,
                  "fallbackDb": -50.0,
                  "preventClipping": false
                }
              }
            }
        """.trimIndent()
        val parsed = parseSettingsBackup(json) as SettingsRestoreResult.Success
        assertEquals(ThemeMode.System, parsed.settings.themeMode)
        assertEquals(NotificationAction.Stop, parsed.settings.notificationAction)
        assertEquals(AppSettings.DEFAULT_COLUMNS, parsed.settings.homeColumns)
        assertEquals(EqualizerSettings.MAX_CROSSFADE_SECONDS, parsed.settings.crossfadeSeconds)
        assertEquals(15f, parsed.settings.replayGain.preampDb, 0f)
        assertEquals(-15f, parsed.settings.replayGain.fallbackDb, 0f)
    }
}
