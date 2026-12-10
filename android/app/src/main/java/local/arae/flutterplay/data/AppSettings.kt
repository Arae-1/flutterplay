// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import local.arae.flutterplay.core.SortOrder
import local.arae.flutterplay.core.SortScope
import local.arae.flutterplay.navigation.Tab
import local.arae.flutterplay.ui.home.HomeSection
import local.arae.flutterplay.ui.home.Tile
import local.arae.flutterplay.ui.theme.ColorSource
import local.arae.flutterplay.ui.theme.CoverPixels
import local.arae.flutterplay.ui.theme.SeedPresets
import local.arae.flutterplay.ui.theme.ThemeSettings
import local.arae.flutterplay.ui.theme.ThemeMode

/** The kind of colour source that the user chose. The seed colour is in [AppSettings.seedArgb]. */
enum class ColorSourceKind { Wallpaper, Seed, AlbumArt }

/** The custom action button shown in the media notification. */
enum class NotificationAction { Stop, Favourite, Shuffle, Repeat, None }

/** An item of a list that the user orders and switches on and off. */
data class Choice<T>(val item: T, val on: Boolean)

/** The chips of the full-screen player that the user can turn off. The chip of the queue position is always on. */
data class ChipSettings(
    val format: Boolean = true,
    val output: Boolean = true,
    val speed: Boolean = true,
    val sleep: Boolean = true,
)

/**
 * The settings of the app that DataStore keeps (ANDROID_ARCHITECTURE.md, section 9). The server profile and the playback state
 * live in the core. The values are plain data, so a screen reads them from one flow.
 */
data class AppSettings(
    val themeMode: ThemeMode = ThemeMode.System,
    val pureBlack: Boolean = false,
    val colorSource: ColorSourceKind = ColorSourceKind.Wallpaper,
    val seedArgb: Int = SeedPresets.default,
    /** All tabs in the order of the user. The tabs that are on show in the bar, and the others show in the More menu. */
    val tabs: List<Choice<Tab>> = defaultTabs(),
    val homeColumns: Int = DEFAULT_COLUMNS,
    val homeTiles: List<Choice<Tile>> = defaultTiles(),
    val homeSections: List<Choice<HomeSection>> = HomeSection.entries.map { Choice(it, true) },
    val progressFill: Boolean = true,
    val chips: ChipSettings = ChipSettings(),
    /** The quality of the streams on a network without a data limit (Wi-Fi, Ethernet). See [qualityFor]. */
    val wifi: StreamQuality = StreamQuality(),
    /** The quality of the streams on a metered network (mobile data). */
    val mobile: StreamQuality = StreamQuality(),
    val cacheLimitMib: Int = DEFAULT_CACHE_MIB,
    /** The limit of the cache for streamed audio in MiB. 0 means no cache. */
    val audioCacheLimitMib: Int = DEFAULT_AUDIO_CACHE_MIB,
    /** The app asked for the permission to show notifications. */
    val notificationAsked: Boolean = false,
    /** The offline storage folder path, or empty for the default internal folder (`filesDir/core/offline`). */
    val offlineStorageDir: String = "",
    /** Interval in seconds between automatic server probes in offline mode. */
    val offlineProbeIntervalSeconds: Int = DEFAULT_OFFLINE_PROBE_INTERVAL_SECONDS,
    /** The downloads wait while the network is metered (OFFLINE_DESIGN.md, section 9.3). */
    val downloadWifiOnly: Boolean = true,
    /** The limit of the downloaded files in GiB. 0 means no limit. */
    val downloadLimitGib: Int = 0,
    /** The format of new downloads. [DownloadFormat.Original] means the file of the server. */
    val downloadFormat: DownloadFormat = DownloadFormat.Original,
    /** The bit rate of new downloads in kbit/s. It counts only when the format is not [DownloadFormat.Original]. */
    val downloadBitRate: Int = DEFAULT_DOWNLOAD_BIT_RATE,
    /**
     * The user chose offline mode. The core does not store the choice (OFFLINE_DESIGN.md, section 11), so the app sends it at each start.
     */
    val manualOffline: Boolean = false,
    val replayGain: ReplayGainSettings = ReplayGainSettings(),
    /** The core may ask lrclib.net for lyrics that the server does not have. It is a request to a third party, so it is off by default. */
    val lookupOnLrclib: Boolean = false,
    val scrobbleEnabled: Boolean = true,
    val privateMode: Boolean = false,
    val playModes: PlayModeSettings = PlayModeSettings(),
    val crossfadeSeconds: Int = 0,
    val equalizer: EqualizerSettings = EqualizerSettings(),
    val equalizerUserPresets: List<EqualizerUserPreset> = emptyList(),
    val showArtistInfo: Boolean = false,
    val showArtistImages: Boolean = true,
    val queueClockTimes: Boolean = false,
    val restoreQueue: Boolean = true,
    val queueWriteIntervalSeconds: Int = DEFAULT_QUEUE_WRITE_INTERVAL_SECONDS,
    val notificationAction: NotificationAction = NotificationAction.Stop,
    val sortOrders: Map<SortScope, SortOrder> = emptyMap(),
    val visualiser: VisualiserSettings = VisualiserSettings(),
) {
    /** The theme of these settings. [cover] is the cover of the playing song, for the colour source "Album art". */
    fun toThemeSettings(cover: CoverPixels?) = ThemeSettings(
        mode = themeMode,
        pureBlack = pureBlack,
        source = when (colorSource) {
            ColorSourceKind.Wallpaper -> ColorSource.Wallpaper
            ColorSourceKind.Seed -> ColorSource.Seed(seedArgb)
            ColorSourceKind.AlbumArt -> ColorSource.AlbumArt(cover)
        },
    )

    /** The tabs of the bar, in order. */
    val barTabs: List<Tab> get() = tabs.filter { it.on }.map { it.item }

    /** The tabs of the More menu, in order. */
    val hiddenTabs: List<Tab> get() = tabs.filterNot { it.on }.map { it.item }

    val shownTiles: List<Tile> get() = homeTiles.filter { it.on }.map { it.item }

    val shownSections: List<HomeSection> get() = homeSections.filter { it.on }.map { it.item }

    /**
     * The settings after a tab is switched. A switch that would leave the bar with fewer than 2 or more than 4 tabs does nothing.
     * The switched tab moves to the end of its new group, keeping enabled tabs before disabled tabs.
     */
    fun withTab(tab: Tab, on: Boolean): AppSettings {
        val current = tabs.firstOrNull { it.item == tab } ?: return this
        if (current.on == on) return this
        val count = barTabs.size
        if (on && count >= MAX_BAR_TABS || !on && count <= MIN_BAR_TABS) return this
        val enabled = tabs.filter { it.on && it.item != tab }
        val disabled = tabs.filter { !it.on && it.item != tab }
        val updated = Choice(tab, on)
        return copy(
            tabs = if (on) enabled + updated + disabled else enabled + disabled + updated,
        )
    }

    /** Moves a tab within the enabled (`on = true`) or disabled (`on = false`) group, keeping `enabled + disabled` order. */
    fun moveTabInGroup(on: Boolean, from: Int, to: Int): AppSettings {
        val (enabled, disabled) = tabs.partition { it.on }
        val group = if (on) enabled else disabled
        if (from !in group.indices || to !in group.indices || from == to) return this
        val reordered = group.toMutableList().also { it.add(to, it.removeAt(from)) }
        return copy(tabs = if (on) reordered + disabled else enabled + reordered)
    }

    fun resetAppearance(): AppSettings = AppSettings().let { d ->
        copy(
            themeMode = d.themeMode,
            pureBlack = d.pureBlack,
            colorSource = d.colorSource,
            seedArgb = d.seedArgb,
            showArtistInfo = d.showArtistInfo,
            showArtistImages = d.showArtistImages,
        )
    }

    fun resetBottomBar(): AppSettings = AppSettings().let { d ->
        copy(tabs = d.tabs, progressFill = d.progressFill)
    }

    fun resetHomeGrid(): AppSettings = AppSettings().let { d ->
        copy(homeColumns = d.homeColumns, homeTiles = d.homeTiles, homeSections = d.homeSections)
    }

    fun resetNowPlaying(): AppSettings = AppSettings().let { d ->
        copy(chips = d.chips, visualiser = d.visualiser)
    }

    fun resetPlayback(): AppSettings = AppSettings().let { d ->
        copy(
            wifi = d.wifi,
            mobile = d.mobile,
            crossfadeSeconds = d.crossfadeSeconds,
            equalizer = d.equalizer,
            replayGain = d.replayGain,
            lookupOnLrclib = d.lookupOnLrclib,
            scrobbleEnabled = d.scrobbleEnabled,
            privateMode = d.privateMode,
            playModes = d.playModes,
            restoreQueue = d.restoreQueue,
            queueWriteIntervalSeconds = d.queueWriteIntervalSeconds,
            notificationAction = d.notificationAction,
        )
    }

    fun resetDownloads(): AppSettings = AppSettings().let { d ->
        copy(
            manualOffline = d.manualOffline,
            offlineProbeIntervalSeconds = d.offlineProbeIntervalSeconds,
            downloadWifiOnly = d.downloadWifiOnly,
            downloadFormat = d.downloadFormat,
            downloadBitRate = d.downloadBitRate,
            downloadLimitGib = d.downloadLimitGib,
        )
    }

    fun resetData(): AppSettings = AppSettings().let { d ->
        copy(cacheLimitMib = d.cacheLimitMib, audioCacheLimitMib = d.audioCacheLimitMib)
    }

    companion object {
        const val MIN_BAR_TABS = 2
        const val MAX_BAR_TABS = 4
        const val DEFAULT_COLUMNS = 3
        val COLUMN_CHOICES = listOf(2, 3, 4)

        /** The limits of the cover cache in MiB that the user can choose. */
        val CACHE_CHOICES_MIB = listOf(64, 128, 256, 512, 1024)
        const val DEFAULT_CACHE_MIB = 128

        /** The limits of the audio cache in MiB that the user can choose. 0 is no cache. */
        val AUDIO_CACHE_CHOICES_MIB = listOf(0, 256, 512, 1024, 2048, 5120)
        const val DEFAULT_AUDIO_CACHE_MIB = 512

        /** The maximum bit rates that the user can choose, in kilobits per second. 0 is the original file. */
        val BIT_RATE_CHOICES = listOf(0, 320, 256, 192, 128, 96)

        /** The limits of the downloaded files in GiB that the user can choose. 0 is no limit. */
        val DOWNLOAD_LIMIT_CHOICES_GIB = listOf(0, 2, 5, 10, 20, 50)

        /** The intervals in seconds for saving the queue to the server (core: QUEUE_WRITE_INTERVALS). */
        val QUEUE_WRITE_INTERVAL_CHOICES = listOf(5, 10, 15, 30, 60)
        const val DEFAULT_QUEUE_WRITE_INTERVAL_SECONDS = 15

        /** The intervals in seconds between automatic server probes in offline mode. */
        val OFFLINE_PROBE_INTERVAL_CHOICES = listOf(10, 15, 30, 60, 120, 300)
        const val DEFAULT_OFFLINE_PROBE_INTERVAL_SECONDS = 30

        private val DEFAULT_BAR = listOf(Tab.Home, Tab.Library, Tab.Search, Tab.Queue)

        fun defaultTabs(): List<Choice<Tab>> = (DEFAULT_BAR + (Tab.entries - DEFAULT_BAR.toSet())).map { Choice(it, it in DEFAULT_BAR) }

        private val DEFAULT_TILES = listOf(Tile.Albums, Tile.Artists, Tile.Songs, Tile.Playlists, Tile.Favourites, Tile.Random)

        fun defaultTiles(): List<Choice<Tile>> = Tile.entries.map { Choice(it, it in DEFAULT_TILES) }
    }
}

/** How [AppSettings] maps to the keys of the preferences. A value that is missing or not valid gives the default. */
internal object SettingsKeys {
    private val themeMode = stringPreferencesKey("theme_mode")
    private val pureBlack = booleanPreferencesKey("pure_black")
    private val colorSource = stringPreferencesKey("color_source")
    private val seed = intPreferencesKey("seed_argb")
    private val tabs = stringPreferencesKey("bar_tabs")
    private val columns = intPreferencesKey("home_columns")
    private val tiles = stringPreferencesKey("home_tiles")
    private val sections = stringPreferencesKey("home_sections")
    private val progressFill = booleanPreferencesKey("progress_fill")
    private val chipFormat = booleanPreferencesKey("chip_format")
    private val chipOutput = booleanPreferencesKey("chip_output")
    private val chipSpeed = booleanPreferencesKey("chip_speed")
    private val chipSleep = booleanPreferencesKey("chip_sleep")
    private val wifiMaxBitRate = intPreferencesKey("wifi_max_bit_rate")
    private val wifiFormat = stringPreferencesKey("wifi_transcode_format")
    private val mobileMaxBitRate = intPreferencesKey("mobile_max_bit_rate")
    private val mobileFormat = stringPreferencesKey("mobile_transcode_format")

    // The keys of the version with one quality for all networks. A value of these keys is the start value of both sets.
    private val legacyMaxBitRate = intPreferencesKey("max_bit_rate")
    private val legacyFormat = stringPreferencesKey("transcode_format")
    private val cacheLimit = intPreferencesKey("cache_limit_mib")
    private val audioCacheLimit = intPreferencesKey("audio_cache_limit_mib")
    private val notificationAsked = booleanPreferencesKey("notification_asked")
    private val offlineStorageDir = stringPreferencesKey("offline_storage_dir")
    private val offlineProbeIntervalSeconds = intPreferencesKey("offline_probe_interval_seconds")
    private val downloadWifiOnly = booleanPreferencesKey("download_wifi_only")
    private val downloadLimit = intPreferencesKey("download_limit_gib")
    private val downloadFormat = stringPreferencesKey("download_format")
    private val downloadBitRate = intPreferencesKey("download_bit_rate")
    private val manualOffline = booleanPreferencesKey("manual_offline")
    private val replayGainMode = stringPreferencesKey("replay_gain_mode")
    private val replayGainPreamp = floatPreferencesKey("replay_gain_preamp_db")
    private val replayGainFallback = floatPreferencesKey("replay_gain_fallback_db")
    private val replayGainClipping = booleanPreferencesKey("replay_gain_prevent_clipping")
    private val lookupOnLrclib = booleanPreferencesKey("lookup_on_lrclib")
    private val scrobbleEnabled = booleanPreferencesKey("scrobble_enabled")
    private val privateMode = booleanPreferencesKey("private_mode")
    private val shuffleStyle = stringPreferencesKey("shuffle_style")
    private val repeatCount = intPreferencesKey("repeat_count")
    private val autoContinue = booleanPreferencesKey("auto_continue")
    private val pitchCorrection = booleanPreferencesKey("pitch_correction")
    private val crossfadeSeconds = intPreferencesKey("crossfade_seconds")
    private val eqEnabled = booleanPreferencesKey("eq_enabled")
    private val eqAutoHeadroom = booleanPreferencesKey("eq_auto_headroom")
    private val eqPreamp = floatPreferencesKey("eq_preamp_db")
    private val eqGains = stringPreferencesKey("eq_gains_db")
    private val eqUserPresets = stringPreferencesKey("eq_user_presets")
    private val showArtistInfo = booleanPreferencesKey("show_artist_info")
    private val showArtistImages = booleanPreferencesKey("show_artist_images")
    private val queueClockTimes = booleanPreferencesKey("queue_clock_times")
    private val restoreQueue = booleanPreferencesKey("restore_queue")
    private val queueWriteIntervalSeconds = intPreferencesKey("queue_write_interval_seconds")
    private val notificationAction = stringPreferencesKey("notification_action")
    private val sortOrders = stringPreferencesKey("sort_orders")
    private val visualiserEnabled = booleanPreferencesKey("visualiser_enabled")
    private val visualiserStyle = stringPreferencesKey("visualiser_style")
    private val visualiserSensitivity = floatPreferencesKey("visualiser_sensitivity_db")
    private val visualiserGradient = booleanPreferencesKey("visualiser_gradient") // legacy key
    private val visualiserCoverPlacement = stringPreferencesKey("visualiser_cover_placement")
    private val visualiserShowInSheetBackdrop = booleanPreferencesKey("visualiser_show_in_sheet_backdrop")
    private val visualiserShowInStrip = booleanPreferencesKey("visualiser_show_in_strip")
    private val visualiserShowInMiniPlayer = booleanPreferencesKey("visualiser_show_in_mini_player")
    private val visualiserBackdropOpacity = floatPreferencesKey("visualiser_backdrop_opacity")
    private val visualiserBarCount = intPreferencesKey("visualiser_bar_count")
    private val visualiserBarGap = floatPreferencesKey("visualiser_bar_gap")
    private val visualiserCornerRadius = floatPreferencesKey("visualiser_corner_radius")
    private val visualiserPeakHold = booleanPreferencesKey("visualiser_peak_hold")
    private val visualiserPeakHoldMs = intPreferencesKey("visualiser_peak_hold_ms")
    private val visualiserPeakFallSpeed = floatPreferencesKey("visualiser_peak_fall_speed")
    private val visualiserSymmetry = stringPreferencesKey("visualiser_symmetry")
    private val visualiserIdleStyle = stringPreferencesKey("visualiser_idle_style")
    private val visualiserWaveformSmooth = booleanPreferencesKey("visualiser_waveform_smooth")
    private val visualiserGlow = booleanPreferencesKey("visualiser_glow")
    private val visualiserOpacity = floatPreferencesKey("visualiser_opacity")
    private val visualiserStripHeightDp = intPreferencesKey("visualiser_strip_height_dp")
    private val visualiserColourMode = stringPreferencesKey("visualiser_colour_mode")
    private val visualiserGradientMode = stringPreferencesKey("visualiser_gradient_mode")
    private val visualiserCustomColourArgb = intPreferencesKey("visualiser_custom_colour_argb")
    private val visualiserMidColourArgb = intPreferencesKey("visualiser_mid_colour_argb")
    private val visualiserSecondColourArgb = intPreferencesKey("visualiser_second_colour_argb")
    private val visualiserUseThreeStop = booleanPreferencesKey("visualiser_use_three_stop")
    private val visualiserVerticalFade = booleanPreferencesKey("visualiser_vertical_fade")
    private val visualiserEnforceContrast = booleanPreferencesKey("visualiser_enforce_contrast")
    private val visualiserFrequencyTiltDb = floatPreferencesKey("visualiser_frequency_tilt_db")
    private val visualiserAttackMs = intPreferencesKey("visualiser_attack_ms")
    private val visualiserReleaseMs = intPreferencesKey("visualiser_release_ms")
    private val visualiserSyncOffsetMs = intPreferencesKey("visualiser_sync_offset_ms")
    private val visualiserHighRefresh = booleanPreferencesKey("visualiser_high_refresh")
    private val visualiserCustomPresets = stringPreferencesKey("visualiser_custom_presets")

    fun read(preferences: Preferences): AppSettings {
        val defaults = AppSettings()
        return AppSettings(
            themeMode = preferences[themeMode].toEnum(defaults.themeMode),
            pureBlack = preferences[pureBlack] ?: defaults.pureBlack,
            colorSource = preferences[colorSource].toEnum(defaults.colorSource),
            seedArgb = preferences[seed] ?: defaults.seedArgb,
            tabs = decodeChoices(preferences[tabs], defaults.tabs),
            homeColumns = preferences[columns]?.takeIf { it in AppSettings.COLUMN_CHOICES } ?: defaults.homeColumns,
            homeTiles = decodeChoices(preferences[tiles], defaults.homeTiles),
            homeSections = decodeChoices(preferences[sections], defaults.homeSections),
            progressFill = preferences[progressFill] ?: defaults.progressFill,
            chips = ChipSettings(
                format = preferences[chipFormat] ?: defaults.chips.format,
                output = preferences[chipOutput] ?: defaults.chips.output,
                speed = preferences[chipSpeed] ?: defaults.chips.speed,
                sleep = preferences[chipSleep] ?: defaults.chips.sleep,
            ),
            wifi = readQuality(preferences, wifiMaxBitRate, wifiFormat),
            mobile = readQuality(preferences, mobileMaxBitRate, mobileFormat),
            cacheLimitMib = preferences[cacheLimit]?.takeIf { it in AppSettings.CACHE_CHOICES_MIB } ?: defaults.cacheLimitMib,
            audioCacheLimitMib = preferences[audioCacheLimit]?.takeIf { it in AppSettings.AUDIO_CACHE_CHOICES_MIB } ?: defaults.audioCacheLimitMib,
            notificationAsked = preferences[notificationAsked] ?: defaults.notificationAsked,
            offlineStorageDir = preferences[offlineStorageDir] ?: defaults.offlineStorageDir,
            offlineProbeIntervalSeconds = preferences[offlineProbeIntervalSeconds]
                ?.takeIf { it in AppSettings.OFFLINE_PROBE_INTERVAL_CHOICES }
                ?: defaults.offlineProbeIntervalSeconds,
            downloadWifiOnly = preferences[downloadWifiOnly] ?: defaults.downloadWifiOnly,
            downloadLimitGib = preferences[downloadLimit]?.takeIf { it >= 0 } ?: defaults.downloadLimitGib,
            downloadFormat = preferences[downloadFormat].toEnum(defaults.downloadFormat),
            downloadBitRate = preferences[downloadBitRate]?.takeIf { it in DOWNLOAD_BIT_RATES } ?: defaults.downloadBitRate,
            manualOffline = preferences[manualOffline] ?: defaults.manualOffline,
            replayGain = ReplayGainSettings(
                mode = preferences[replayGainMode].toEnum(defaults.replayGain.mode),
                preampDb = preferences[replayGainPreamp]?.let(ReplayGainSettings::limited) ?: defaults.replayGain.preampDb,
                fallbackDb = preferences[replayGainFallback]?.let(ReplayGainSettings::limited) ?: defaults.replayGain.fallbackDb,
                preventClipping = preferences[replayGainClipping] ?: defaults.replayGain.preventClipping,
            ),
            lookupOnLrclib = preferences[lookupOnLrclib] ?: defaults.lookupOnLrclib,
            scrobbleEnabled = preferences[scrobbleEnabled] ?: defaults.scrobbleEnabled,
            privateMode = preferences[privateMode] ?: defaults.privateMode,
            playModes = PlayModeSettings(
                shuffleStyle = preferences[shuffleStyle].toEnum(defaults.playModes.shuffleStyle),
                repeatCount = preferences[repeatCount]?.takeIf { it in PlayModeSettings.REPEAT_COUNTS } ?: defaults.playModes.repeatCount,
                autoContinue = preferences[autoContinue] ?: defaults.playModes.autoContinue,
                pitchCorrection = preferences[pitchCorrection] ?: defaults.playModes.pitchCorrection,
            ),
            crossfadeSeconds = (preferences[crossfadeSeconds] ?: defaults.crossfadeSeconds)
                .coerceIn(0, EqualizerSettings.MAX_CROSSFADE_SECONDS),
            equalizer = EqualizerSettings(
                enabled = preferences[eqEnabled] ?: defaults.equalizer.enabled,
                autoHeadroom = preferences[eqAutoHeadroom] ?: defaults.equalizer.autoHeadroom,
                preampDb = preferences[eqPreamp]?.let(EqualizerSettings::limited) ?: defaults.equalizer.preampDb,
                gainsDb = decodeGains(preferences[eqGains]),
            ),
            equalizerUserPresets = decodeUserPresets(preferences[eqUserPresets]),
            showArtistInfo = preferences[showArtistInfo] ?: defaults.showArtistInfo,
            showArtistImages = preferences[showArtistImages] ?: defaults.showArtistImages,
            queueClockTimes = preferences[queueClockTimes] ?: defaults.queueClockTimes,
            restoreQueue = preferences[restoreQueue] ?: defaults.restoreQueue,
            queueWriteIntervalSeconds = preferences[queueWriteIntervalSeconds]
                ?.takeIf { it in AppSettings.QUEUE_WRITE_INTERVAL_CHOICES }
                ?: defaults.queueWriteIntervalSeconds,
            notificationAction = preferences[notificationAction].toEnum(defaults.notificationAction),
            sortOrders = decodeSortOrders(preferences[sortOrders]),
            visualiser = readVisualiser(preferences, defaults.visualiser),
        )
    }

    fun write(preferences: MutablePreferences, settings: AppSettings) {
        preferences[themeMode] = settings.themeMode.name
        preferences[pureBlack] = settings.pureBlack
        preferences[colorSource] = settings.colorSource.name
        preferences[seed] = settings.seedArgb
        preferences[tabs] = encodeChoices(settings.tabs)
        preferences[columns] = settings.homeColumns
        preferences[tiles] = encodeChoices(settings.homeTiles)
        preferences[sections] = encodeChoices(settings.homeSections)
        preferences[progressFill] = settings.progressFill
        preferences[chipFormat] = settings.chips.format
        preferences[chipOutput] = settings.chips.output
        preferences[chipSpeed] = settings.chips.speed
        preferences[chipSleep] = settings.chips.sleep
        preferences[wifiMaxBitRate] = settings.wifi.maxBitRate
        preferences[wifiFormat] = settings.wifi.format.name
        preferences[mobileMaxBitRate] = settings.mobile.maxBitRate
        preferences[mobileFormat] = settings.mobile.format.name
        preferences.remove(legacyMaxBitRate)
        preferences.remove(legacyFormat)
        preferences[cacheLimit] = settings.cacheLimitMib
        preferences[audioCacheLimit] = settings.audioCacheLimitMib
        preferences[notificationAsked] = settings.notificationAsked
        preferences[offlineStorageDir] = settings.offlineStorageDir
        preferences[offlineProbeIntervalSeconds] = settings.offlineProbeIntervalSeconds
        preferences[downloadWifiOnly] = settings.downloadWifiOnly
        preferences[downloadLimit] = settings.downloadLimitGib
        preferences[downloadFormat] = settings.downloadFormat.name
        preferences[downloadBitRate] = settings.downloadBitRate
        preferences[manualOffline] = settings.manualOffline
        preferences[replayGainMode] = settings.replayGain.mode.name
        preferences[replayGainPreamp] = settings.replayGain.preampDb
        preferences[replayGainFallback] = settings.replayGain.fallbackDb
        preferences[replayGainClipping] = settings.replayGain.preventClipping
        preferences[lookupOnLrclib] = settings.lookupOnLrclib
        preferences[scrobbleEnabled] = settings.scrobbleEnabled
        preferences[privateMode] = settings.privateMode
        preferences[shuffleStyle] = settings.playModes.shuffleStyle.name
        preferences[repeatCount] = settings.playModes.repeatCount
        preferences[autoContinue] = settings.playModes.autoContinue
        preferences[pitchCorrection] = settings.playModes.pitchCorrection
        preferences[crossfadeSeconds] = settings.crossfadeSeconds.coerceIn(0, EqualizerSettings.MAX_CROSSFADE_SECONDS)
        preferences[eqEnabled] = settings.equalizer.enabled
        preferences[eqAutoHeadroom] = settings.equalizer.autoHeadroom
        preferences[eqPreamp] = settings.equalizer.preampDb
        preferences[eqGains] = encodeGains(settings.equalizer.gainsDb)
        preferences[eqUserPresets] = encodeUserPresets(settings.equalizerUserPresets)
        preferences[showArtistInfo] = settings.showArtistInfo
        preferences[showArtistImages] = settings.showArtistImages
        preferences[queueClockTimes] = settings.queueClockTimes
        preferences[restoreQueue] = settings.restoreQueue
        preferences[queueWriteIntervalSeconds] = settings.queueWriteIntervalSeconds
        preferences[notificationAction] = settings.notificationAction.name
        preferences[sortOrders] = encodeSortOrders(settings.sortOrders)
        writeVisualiser(preferences, settings.visualiser)
    }

    private fun readVisualiser(preferences: Preferences, defaults: VisualiserSettings): VisualiserSettings {
        val rawGradientMode = preferences[visualiserGradientMode]
        val legacyGradient = preferences[visualiserGradient]
        val gradientMode = when {
            rawGradientMode != null -> rawGradientMode.toEnum(defaults.gradientMode)
            legacyGradient != null -> if (legacyGradient) VisualiserGradientMode.Vertical else VisualiserGradientMode.None
            else -> defaults.gradientMode
        }
        return VisualiserSettings(
            enabled = preferences[visualiserEnabled] ?: defaults.enabled,
            style = preferences[visualiserStyle].toEnum(defaults.style),
            coverPlacement = preferences[visualiserCoverPlacement].toEnum(defaults.coverPlacement),
            showInSheetBackdrop = preferences[visualiserShowInSheetBackdrop] ?: defaults.showInSheetBackdrop,
            showInStrip = preferences[visualiserShowInStrip] ?: defaults.showInStrip,
            showInMiniPlayer = preferences[visualiserShowInMiniPlayer] ?: defaults.showInMiniPlayer,
            backdropOpacity = preferences[visualiserBackdropOpacity]?.let(VisualiserSettings::limitedBackdropOpacity)
                ?: defaults.backdropOpacity,
            barCount = preferences[visualiserBarCount]?.let(VisualiserSettings::limitedBarCount) ?: defaults.barCount,
            barGap = preferences[visualiserBarGap]?.let(VisualiserSettings::limitedBarGap) ?: defaults.barGap,
            cornerRadius = preferences[visualiserCornerRadius]?.let(VisualiserSettings::limitedCornerRadius)
                ?: defaults.cornerRadius,
            peakHold = preferences[visualiserPeakHold] ?: defaults.peakHold,
            peakHoldMs = preferences[visualiserPeakHoldMs]?.let(VisualiserSettings::limitedPeakHoldMs)
                ?: defaults.peakHoldMs,
            peakFallSpeed = preferences[visualiserPeakFallSpeed]?.let(VisualiserSettings::limitedPeakFallSpeed)
                ?: defaults.peakFallSpeed,
            symmetry = preferences[visualiserSymmetry].toEnum(defaults.symmetry),
            idleStyle = preferences[visualiserIdleStyle].toEnum(defaults.idleStyle),
            waveformSmooth = preferences[visualiserWaveformSmooth] ?: defaults.waveformSmooth,
            glow = preferences[visualiserGlow] ?: defaults.glow,
            opacity = preferences[visualiserOpacity]?.let(VisualiserSettings::limitedOpacity) ?: defaults.opacity,
            stripHeightDp = preferences[visualiserStripHeightDp]?.let(VisualiserSettings::limitedStripHeightDp)
                ?: defaults.stripHeightDp,
            colourMode = preferences[visualiserColourMode].toEnum(defaults.colourMode),
            gradientMode = gradientMode,
            customColourArgb = preferences[visualiserCustomColourArgb] ?: defaults.customColourArgb,
            midColourArgb = preferences[visualiserMidColourArgb] ?: defaults.midColourArgb,
            secondColourArgb = preferences[visualiserSecondColourArgb] ?: defaults.secondColourArgb,
            useThreeStop = preferences[visualiserUseThreeStop] ?: defaults.useThreeStop,
            verticalFade = preferences[visualiserVerticalFade] ?: defaults.verticalFade,
            enforceContrast = preferences[visualiserEnforceContrast] ?: defaults.enforceContrast,
            sensitivityDb = preferences[visualiserSensitivity]?.let(VisualiserSettings::limitedSensitivity)
                ?: defaults.sensitivityDb,
            frequencyTiltDb = preferences[visualiserFrequencyTiltDb]?.let(VisualiserSettings::limitedFrequencyTilt)
                ?: defaults.frequencyTiltDb,
            attackMs = preferences[visualiserAttackMs]?.let(VisualiserSettings::limitedAttackMs) ?: defaults.attackMs,
            releaseMs = preferences[visualiserReleaseMs]?.let(VisualiserSettings::limitedReleaseMs)
                ?: defaults.releaseMs,
            syncOffsetMs = preferences[visualiserSyncOffsetMs]?.let(VisualiserSettings::limitedSyncOffsetMs)
                ?: defaults.syncOffsetMs,
            highRefresh = preferences[visualiserHighRefresh] ?: defaults.highRefresh,
            customPresets = decodeVisualiserPresetsJsonString(preferences[visualiserCustomPresets]),
        )
    }

    private fun writeVisualiser(preferences: MutablePreferences, v: VisualiserSettings) {
        preferences[visualiserEnabled] = v.enabled
        preferences[visualiserStyle] = v.style.name
        preferences[visualiserCoverPlacement] = v.coverPlacement.name
        preferences[visualiserShowInSheetBackdrop] = v.showInSheetBackdrop
        preferences[visualiserShowInStrip] = v.showInStrip
        preferences[visualiserShowInMiniPlayer] = v.showInMiniPlayer
        preferences[visualiserBackdropOpacity] = v.backdropOpacity
        preferences[visualiserBarCount] = v.barCount
        preferences[visualiserBarGap] = v.barGap
        preferences[visualiserCornerRadius] = v.cornerRadius
        preferences[visualiserPeakHold] = v.peakHold
        preferences[visualiserPeakHoldMs] = v.peakHoldMs
        preferences[visualiserPeakFallSpeed] = v.peakFallSpeed
        preferences[visualiserSymmetry] = v.symmetry.name
        preferences[visualiserIdleStyle] = v.idleStyle.name
        preferences[visualiserWaveformSmooth] = v.waveformSmooth
        preferences[visualiserGlow] = v.glow
        preferences[visualiserOpacity] = v.opacity
        preferences[visualiserStripHeightDp] = v.stripHeightDp
        preferences[visualiserColourMode] = v.colourMode.name
        preferences[visualiserGradientMode] = v.gradientMode.name
        preferences.remove(visualiserGradient)
        preferences[visualiserCustomColourArgb] = v.customColourArgb
        preferences[visualiserMidColourArgb] = v.midColourArgb
        preferences[visualiserSecondColourArgb] = v.secondColourArgb
        preferences[visualiserUseThreeStop] = v.useThreeStop
        preferences[visualiserVerticalFade] = v.verticalFade
        preferences[visualiserEnforceContrast] = v.enforceContrast
        preferences[visualiserSensitivity] = v.sensitivityDb
        preferences[visualiserFrequencyTiltDb] = v.frequencyTiltDb
        preferences[visualiserAttackMs] = v.attackMs
        preferences[visualiserReleaseMs] = v.releaseMs
        preferences[visualiserSyncOffsetMs] = v.syncOffsetMs
        preferences[visualiserHighRefresh] = v.highRefresh
        preferences[visualiserCustomPresets] = encodeVisualiserPresetsJson(v.customPresets)
    }

    /** The quality of a network. A missing value (the file of an older version) comes from the old key for all networks, else it is the default. */
    private fun readQuality(
        preferences: Preferences,
        maxBitRate: Preferences.Key<Int>,
        format: Preferences.Key<String>,
    ) = StreamQuality(
        maxBitRate = (preferences[maxBitRate] ?: preferences[legacyMaxBitRate])
            ?.takeIf { it in AppSettings.BIT_RATE_CHOICES } ?: StreamQuality().maxBitRate,
        format = (preferences[format] ?: preferences[legacyFormat]).toEnum(StreamQuality().format),
    )

    private inline fun <reified E : Enum<E>> String?.toEnum(default: E): E =
        enumValues<E>().firstOrNull { it.name == this } ?: default
}

/** The text of an ordered list: the names of the items in order, each with `:1` (on) or `:0` (off), separated by commas. */
internal fun <T : Enum<T>> encodeChoices(choices: List<Choice<T>>): String =
    choices.joinToString(",") { "${it.item.name}:${if (it.on) 1 else 0}" }

/**
 * The list of a text. An item that the text does not name (a new item of a later version) follows at the end with the state of
 * the default. A name that no item has is dropped.
 */
internal fun <T : Enum<T>> decodeChoices(text: String?, defaults: List<Choice<T>>): List<Choice<T>> {
    if (text == null) return defaults
    val byName = defaults.associateBy { it.item.name }
    val read = text.split(',').mapNotNull { part ->
        val name = part.substringBefore(':')
        val default = byName[name] ?: return@mapNotNull null
        Choice(default.item, part.substringAfter(':', "") != "0")
    }.distinctBy { it.item }
    return read + defaults.filter { default -> read.none { it.item == default.item } }
}

/** Encodes saved sort orders as `SCOPE:field:asc|desc` entries separated by `;`. */
internal fun encodeSortOrders(orders: Map<SortScope, SortOrder>): String =
    orders.entries.joinToString(";") { (scope, order) ->
        "${scope.name}:${order.field}:${if (order.descending) "desc" else "asc"}"
    }

/** Decodes saved sort orders, ignoring malformed or unknown entries. */
internal fun decodeSortOrders(text: String?): Map<SortScope, SortOrder> {
    if (text.isNullOrBlank()) return emptyMap()
    val result = mutableMapOf<SortScope, SortOrder>()
    for (entry in text.split(';')) {
        val parts = entry.split(':')
        if (parts.size != 3) continue
        val scope = SortScope.entries.firstOrNull { it.name == parts[0] } ?: continue
        val field = parts[1].trim()
        if (field.isEmpty()) continue
        result[scope] = SortOrder(field = field, descending = parts[2] == "desc")
    }
    return result
}
