// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.mutablePreferencesOf
import androidx.datastore.preferences.core.stringPreferencesKey
import local.arae.flutterplay.navigation.Tab
import local.arae.flutterplay.ui.home.HomeSection
import local.arae.flutterplay.ui.home.Tile
import local.arae.flutterplay.ui.theme.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class AppSettingsTest {
    @Test
    fun theDefaultsAreTheDesignDefaults() {
        val settings = AppSettings()
        assertEquals(listOf(Tab.Home, Tab.Library, Tab.Search, Tab.Queue), settings.barTabs)
        assertEquals(listOf(Tab.Playlists, Tab.Favourites, Tab.Downloads, Tab.Group, Tab.Settings), settings.hiddenTabs)
        assertEquals(listOf(Tile.Albums, Tile.Artists, Tile.Songs, Tile.Playlists, Tile.Favourites, Tile.Random), settings.shownTiles)
        assertEquals(HomeSection.entries, settings.shownSections)
        assertEquals(3, settings.homeColumns)
        assertEquals(StreamQuality(0, TranscodeFormat.ServerDefault), settings.wifi)
        assertEquals(StreamQuality(0, TranscodeFormat.ServerDefault), settings.mobile)
        assertEquals(true, settings.downloadWifiOnly)
        assertEquals(0, settings.downloadLimitGib)
        assertEquals(DownloadFormat.Original, settings.downloadFormat)
        assertEquals(192, settings.downloadBitRate)
        assertEquals(false, settings.manualOffline)
        assertEquals(512, settings.audioCacheLimitMib)
        assertEquals(ReplayGainSettings(ReplayGainMode.Off, 0f, 0f, true), settings.replayGain)
        assertEquals(false, settings.lookupOnLrclib)
        assertEquals(true, settings.scrobbleEnabled)
        assertEquals(false, settings.privateMode)
        assertEquals(PlayModeSettings(ShuffleStyle.Random, 1, autoContinue = false, pitchCorrection = true), settings.playModes)
        assertEquals(false, settings.showArtistInfo)
        assertEquals(true, settings.showArtistImages)
        assertEquals(VisualiserSettings(), settings.visualiser)
        assertEquals(NotificationAction.Stop, settings.notificationAction)
        assertEquals(ChipSettings(format = true, output = true, speed = true, sleep = true), settings.chips)
        assertEquals(true, SettingsKeys.read(mutablePreferencesOf()).chips.speed)
    }

    @Test
    fun theReplayGainValuesStayInsideTheLimitsOnAStep() {
        assertEquals(15f, ReplayGainSettings.limited(40f), 0f)
        assertEquals(-15f, ReplayGainSettings.limited(-40f), 0f)
        assertEquals(2.5f, ReplayGainSettings.limited(2.6f), 0f)
        assertEquals(-1f, ReplayGainSettings.limited(-0.9f), 0f)
        assertEquals(0f, ReplayGainSettings.limited(Float.NaN), 0f)
        val preferences = mutablePreferencesOf()
        preferences[androidx.datastore.preferences.core.floatPreferencesKey("replay_gain_preamp_db")] = 99f
        preferences[stringPreferencesKey("replay_gain_mode")] = "nonsense"
        val read = SettingsKeys.read(preferences).replayGain
        assertEquals(15f, read.preampDb, 0f)
        assertEquals(ReplayGainMode.Off, read.mode)
    }

    @Test
    fun theSettingsSurviveTheKeys() {
        val changed = AppSettings(
            themeMode = ThemeMode.Dark,
            pureBlack = true,
            colorSource = ColorSourceKind.Seed,
            seedArgb = 0xFF112233.toInt(),
            tabs = AppSettings.defaultTabs().reversed(),
            homeColumns = 4,
            homeTiles = AppSettings.defaultTiles().reversed(),
            homeSections = HomeSection.entries.reversed().map { Choice(it, it != HomeSection.RandomAlbums) },
            progressFill = false,
            chips = ChipSettings(format = false, sleep = false),
            wifi = StreamQuality(320, TranscodeFormat.Mp3),
            mobile = StreamQuality(96, TranscodeFormat.Opus),
            cacheLimitMib = 512,
            audioCacheLimitMib = 0,
            notificationAsked = true,
            downloadWifiOnly = false,
            downloadLimitGib = 5,
            downloadFormat = DownloadFormat.Aac,
            downloadBitRate = 256,
            manualOffline = true,
            replayGain = ReplayGainSettings(ReplayGainMode.Album, preampDb = 3.5f, fallbackDb = -2f, preventClipping = false),
            lookupOnLrclib = true,
            scrobbleEnabled = false,
            privateMode = true,
            playModes = PlayModeSettings(ShuffleStyle.Weighted, repeatCount = 5, autoContinue = true, pitchCorrection = false),
            showArtistInfo = true,
            showArtistImages = false,
            notificationAction = NotificationAction.Shuffle,
            visualiser = VisualiserSettings(
                enabled = true,
                style = VisualiserStyle.MirroredBars,
                coverPlacement = CoverVisualiserPlacement.AroundArt,
                showInSheetBackdrop = false,
                showInStrip = true,
                showInMiniPlayer = true,
                backdropOpacity = 0.35f,
                barCount = 48,
                barGap = 0.3f,
                cornerRadius = 0.5f,
                peakHold = false,
                peakHoldMs = 700,
                peakFallSpeed = 1.5f,
                symmetry = VisualiserSymmetry.CenterOut,
                idleStyle = VisualiserIdleStyle.Breathe,
                waveformSmooth = false,
                glow = true,
                opacity = 0.8f,
                stripHeightDp = 44,
                colourMode = VisualiserColourMode.CustomGradient,
                gradientMode = VisualiserGradientMode.Vertical,
                customColourArgb = 0xFF112233.toInt(),
                midColourArgb = 0xFF445566.toInt(),
                secondColourArgb = 0xFF778899.toInt(),
                useThreeStop = true,
                verticalFade = true,
                enforceContrast = false,
                sensitivityDb = 6f,
                frequencyTiltDb = 5.5f,
                attackMs = 40,
                releaseMs = 350,
                syncOffsetMs = 140,
                highRefresh = false,
                customPresets = listOf(
                    VisualiserPreset.fromSettings("my_preset", "My Preset", VisualiserSettings(style = VisualiserStyle.Circular, barCount = 48)),
                ),
            ),
        )
        val preferences = mutablePreferencesOf()
        SettingsKeys.write(preferences, changed)
        assertEquals(changed, SettingsKeys.read(preferences))
    }

    @Test
    fun aPlayModeThatIsNotValidGivesTheDefault() {
        val preferences = mutablePreferencesOf(
            stringPreferencesKey("shuffle_style") to "Chaos",
            intPreferencesKey("repeat_count") to 4,
        )
        assertEquals(PlayModeSettings(), SettingsKeys.read(preferences).playModes)
        // Every count of the choices is valid, and the core accepts all of them (1 up to 10).
        assertEquals(listOf(1, 2, 3, 5, 10), PlayModeSettings.REPEAT_COUNTS)
        for (count in PlayModeSettings.REPEAT_COUNTS) {
            preferences[intPreferencesKey("repeat_count")] = count
            assertEquals(count, SettingsKeys.read(preferences).playModes.repeatCount)
        }
    }

    @Test
    fun aValueThatIsNotValidGivesTheDefault() {
        val preferences = mutablePreferencesOf(
            stringPreferencesKey("theme_mode") to "Purple",
            stringPreferencesKey("bar_tabs") to "Nothing:1,Home:0",
            stringPreferencesKey("wifi_transcode_format") to "Flac",
            intPreferencesKey("mobile_max_bit_rate") to 100,
            stringPreferencesKey("download_format") to "Flac",
            intPreferencesKey("download_bit_rate") to 100,
            intPreferencesKey("audio_cache_limit_mib") to 300,
        )
        val settings = SettingsKeys.read(preferences)
        assertEquals(StreamQuality(), settings.wifi)
        assertEquals(StreamQuality(), settings.mobile)
        assertEquals(ThemeMode.System, settings.themeMode)
        assertEquals(DownloadFormat.Original, settings.downloadFormat)
        assertEquals(192, settings.downloadBitRate)
        assertEquals(512, settings.audioCacheLimitMib)
        // The unknown name goes. Home is off. The tabs that the text does not name follow in the default order.
        assertEquals(Tab.Home, settings.tabs.first().item)
        assertEquals(false, settings.tabs.first().on)
        assertEquals(Tab.entries.toSet(), settings.tabs.map { it.item }.toSet())
    }

    @Test
    fun theOldSingleValuesBecomeTheStartValueOfBothSets() {
        val preferences = mutablePreferencesOf(
            intPreferencesKey("max_bit_rate") to 128,
            stringPreferencesKey("transcode_format") to "Opus",
        )
        val settings = SettingsKeys.read(preferences)
        assertEquals(StreamQuality(128, TranscodeFormat.Opus), settings.wifi)
        assertEquals(StreamQuality(128, TranscodeFormat.Opus), settings.mobile)
    }

    @Test
    fun aNewValueWinsOverTheOldValueAndTheNextWriteRemovesTheOldKeys() {
        val preferences = mutablePreferencesOf(
            intPreferencesKey("max_bit_rate") to 128,
            stringPreferencesKey("transcode_format") to "Opus",
            intPreferencesKey("mobile_max_bit_rate") to 96,
        )
        val migrated = SettingsKeys.read(preferences)
        assertEquals(StreamQuality(128, TranscodeFormat.Opus), migrated.wifi)
        assertEquals(StreamQuality(96, TranscodeFormat.Opus), migrated.mobile)

        SettingsKeys.write(preferences, migrated.copy(wifi = StreamQuality(320, TranscodeFormat.Mp3)))
        assertNull(preferences[intPreferencesKey("max_bit_rate")])
        assertNull(preferences[stringPreferencesKey("transcode_format")])
        val saved = SettingsKeys.read(preferences)
        assertEquals(StreamQuality(320, TranscodeFormat.Mp3), saved.wifi)
        assertEquals(StreamQuality(96, TranscodeFormat.Opus), saved.mobile)
    }

    @Test
    fun theTwoSetsDoNotShareValues() {
        val settings = AppSettings(wifi = StreamQuality(0, TranscodeFormat.ServerDefault), mobile = StreamQuality(96, TranscodeFormat.Mp3))
        assertEquals(settings.wifi, settings.qualityFor(metered = false))
        assertEquals(settings.mobile, settings.qualityFor(metered = true))
    }

    @Test
    fun theBarKeepsBetweenTwoAndFourTabs() {
        var settings = AppSettings()
        settings = settings.withTab(Tab.Queue, false).withTab(Tab.Search, false)
        assertEquals(listOf(Tab.Home, Tab.Library), settings.barTabs)
        assertEquals(
            listOf(Tab.Playlists, Tab.Favourites, Tab.Downloads, Tab.Group, Tab.Settings, Tab.Queue, Tab.Search),
            settings.hiddenTabs,
        )
        assertSame(settings, settings.withTab(Tab.Library, false))
        settings = settings.withTab(Tab.Playlists, true).withTab(Tab.Favourites, true)
        assertEquals(listOf(Tab.Home, Tab.Library, Tab.Playlists, Tab.Favourites), settings.barTabs)
        assertSame(settings, settings.withTab(Tab.Settings, true))
    }

    @Test
    fun moveTabInGroupReordersOnlyThatGroupAndNormalizesOrder() {
        val interleaved = AppSettings(
            tabs = listOf(
                Choice(Tab.Home, true),
                Choice(Tab.Playlists, false),
                Choice(Tab.Library, true),
                Choice(Tab.Favourites, false),
                Choice(Tab.Search, true),
                Choice(Tab.Downloads, false),
                Choice(Tab.Queue, true),
                Choice(Tab.Group, false),
                Choice(Tab.Settings, false),
            ),
        )
        val movedBar = interleaved.moveTabInGroup(on = true, from = 0, to = 2)
        assertEquals(listOf(Tab.Library, Tab.Search, Tab.Home, Tab.Queue), movedBar.barTabs)
        assertEquals(listOf(Tab.Playlists, Tab.Favourites, Tab.Downloads, Tab.Group, Tab.Settings), movedBar.hiddenTabs)
        assertEquals(movedBar.barTabs + movedBar.hiddenTabs, movedBar.tabs.map { it.item })

        val movedOverflow = movedBar.moveTabInGroup(on = false, from = 3, to = 1)
        assertEquals(listOf(Tab.Library, Tab.Search, Tab.Home, Tab.Queue), movedOverflow.barTabs)
        assertEquals(listOf(Tab.Playlists, Tab.Group, Tab.Favourites, Tab.Downloads, Tab.Settings), movedOverflow.hiddenTabs)
        assertSame(movedOverflow, movedOverflow.moveTabInGroup(on = true, from = -1, to = 0))
        assertSame(movedOverflow, movedOverflow.moveTabInGroup(on = false, from = 1, to = 1))
    }

    @Test
    fun sortOrdersAndQueueSyncSettingsRoundTrip() {
        val preferences = mutablePreferencesOf()
        val input = AppSettings(
            queueClockTimes = true,
            restoreQueue = false,
            queueWriteIntervalSeconds = 30,
            sortOrders = mapOf(
                local.arae.flutterplay.core.SortScope.ALBUMS to local.arae.flutterplay.core.SortOrder("year", true),
                local.arae.flutterplay.core.SortScope.SONGS to local.arae.flutterplay.core.SortOrder("plays", false),
            ),
        )
        SettingsKeys.write(preferences, input)
        val read = SettingsKeys.read(preferences)
        assertEquals(true, read.queueClockTimes)
        assertEquals(false, read.restoreQueue)
        assertEquals(30, read.queueWriteIntervalSeconds)
        assertEquals(input.sortOrders, read.sortOrders)
    }

    @Test
    fun offlineStorageAndProbeIntervalRoundTrip() {
        val preferences = mutablePreferencesOf()
        val input = AppSettings(
            offlineStorageDir = "/storage/emulated/0/Android/data/local.arae.flutterplay/files/offline",
            offlineProbeIntervalSeconds = 60,
        )
        SettingsKeys.write(preferences, input)
        val read = SettingsKeys.read(preferences)
        assertEquals(input.offlineStorageDir, read.offlineStorageDir)
        assertEquals(60, read.offlineProbeIntervalSeconds)

        // Invalid probe interval falls back to default.
        preferences[intPreferencesKey("offline_probe_interval_seconds")] = 999
        assertEquals(AppSettings.DEFAULT_OFFLINE_PROBE_INTERVAL_SECONDS, SettingsKeys.read(preferences).offlineProbeIntervalSeconds)
    }

    @Test
    fun perPageResetsOnlyResetTheirOwnFields() {
        val customized = AppSettings(
            themeMode = ThemeMode.Dark,
            pureBlack = true,
            progressFill = false,
            homeColumns = 4,
            chips = ChipSettings(format = false),
            crossfadeSeconds = 5,
            notificationAction = NotificationAction.Repeat,
            downloadLimitGib = 20,
            offlineStorageDir = "/custom/offline",
            offlineProbeIntervalSeconds = 120,
            cacheLimitMib = 512,
            audioCacheLimitMib = 2048,
        )
        val defaults = AppSettings()

        val afterAppearance = customized.resetAppearance()
        assertEquals(defaults.themeMode, afterAppearance.themeMode)
        assertEquals(defaults.pureBlack, afterAppearance.pureBlack)
        assertEquals(false, afterAppearance.progressFill)

        val afterBottomBar = customized.resetBottomBar()
        assertEquals(defaults.progressFill, afterBottomBar.progressFill)
        assertEquals(ThemeMode.Dark, afterBottomBar.themeMode)

        val afterHomeGrid = customized.resetHomeGrid()
        assertEquals(defaults.homeColumns, afterHomeGrid.homeColumns)
        assertEquals(ThemeMode.Dark, afterHomeGrid.themeMode)

        val afterNowPlaying = customized.resetNowPlaying()
        assertEquals(defaults.chips, afterNowPlaying.chips)
        assertEquals(5, afterNowPlaying.crossfadeSeconds)

        val afterPlayback = customized.resetPlayback()
        assertEquals(defaults.crossfadeSeconds, afterPlayback.crossfadeSeconds)
        assertEquals(NotificationAction.Stop, afterPlayback.notificationAction)
        assertEquals(20, afterPlayback.downloadLimitGib)

        val afterDownloads = customized.resetDownloads()
        assertEquals(defaults.downloadLimitGib, afterDownloads.downloadLimitGib)
        assertEquals(defaults.offlineProbeIntervalSeconds, afterDownloads.offlineProbeIntervalSeconds)
        assertEquals("/custom/offline", afterDownloads.offlineStorageDir)
        assertEquals(512, afterDownloads.cacheLimitMib)

        val afterData = customized.resetData()
        assertEquals(defaults.cacheLimitMib, afterData.cacheLimitMib)
        assertEquals(defaults.audioCacheLimitMib, afterData.audioCacheLimitMib)
        assertEquals(20, afterData.downloadLimitGib)
    }
}
