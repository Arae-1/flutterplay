// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay

import android.app.Application
import android.media.session.MediaSession
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import coil3.disk.directory
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import android.app.Activity
import android.os.Bundle
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import local.arae.flutterplay.core.AppPaths
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.data.KeystoreSecretStore
import local.arae.flutterplay.data.SettingsRepository
import local.arae.flutterplay.data.StreamQuality
import local.arae.flutterplay.data.activeStreamQuality
import local.arae.flutterplay.data.downloadNetworkAllowed
import local.arae.flutterplay.data.downloadQualityKey
import local.arae.flutterplay.data.networkEndsOffline
import local.arae.flutterplay.offline.DownloadsNotification
import local.arae.flutterplay.offline.OfflineJobScheduler
import local.arae.flutterplay.data.toCore
import local.arae.flutterplay.group.NsdGroupBrowser
import local.arae.flutterplay.group.NsdGroupPublisher
import local.arae.flutterplay.network.NetworkMeter
import local.arae.flutterplay.network.createHttpClient
import local.arae.flutterplay.network.createRadioHttpClient
import local.arae.flutterplay.playback.AudioCache
import local.arae.flutterplay.playback.AudioFocusController
import local.arae.flutterplay.ui.common.CoverInterceptor
import local.arae.flutterplay.playback.CoreSessionPlayer
import local.arae.flutterplay.playback.ExoAudioPlayer
import local.arae.flutterplay.playback.VisualiserController
import local.arae.flutterplay.platform.TlsVerifier
import local.arae.flutterplay.widget.PlaybackWidgetUpdater

/**
 * Owns the core. The activity and the services (milestone A6) use the same object.
 * The image loader of the app (Coil) loads the covers through the OkHttp client of the app.
 */
class FlutterplayApplication : Application(), SingletonImageLoader.Factory {
    lateinit var core: CoreSession
        private set

    /**
     * The audio engine of the core. The application owns it, so the playback does not depend on an activity
     * (ANDROID_ARCHITECTURE.md, section 6.2).
     */
    lateinit var audio: ExoAudioPlayer
        private set

    /** Secondary audio engine used for crossfade transitions. */
    lateinit var secondaryAudio: ExoAudioPlayer
        private set

    /**
     * The player of the media session. It forwards the commands of the session to the core. One object lives as long as the
     * application, because the listener that it adds to ExoPlayer cannot be removed (see [CoreSessionPlayer]). Main thread only.
     */
    val sessionPlayer by lazy { CoreSessionPlayer(audio.player(), core) }

    /** The platform token of the media session while the `PlaybackService` runs, else null. The output switcher needs it. Main thread only. */
    var playbackSessionToken: MediaSession.Token? = null

    /** The state of the default network. The quality of the streams follows it. */
    lateinit var networkMeter: NetworkMeter
        private set

    /** Schedules the download job. The job service tells it when the system stopped the job. */
    lateinit var offlineJobs: OfflineJobScheduler
        private set

    /** Updates all home screen playback widgets whenever playback state changes. */
    lateinit var widgetUpdater: PlaybackWidgetUpdater
        private set

    /** Real-time audio visualiser controller driven by [ExoAudioPlayer.analysisProcessor]. */
    lateinit var visualiser: VisualiserController
        private set

    /** The maximum bit rate and the format that apply now: the set of the settings for the network that is active. */
    lateinit var streamQuality: StateFlow<StreamQuality>
        private set

    private val downloadNow = MutableStateFlow(false)

    /** True when the user asked for the screen "Downloads" (the notification). The shell shows the screen and sets the value to false. */
    val downloadsRequested = MutableStateFlow(false)

    /** Text shared into the app via `Intent.ACTION_SEND`. The shell opens the import dialog and clears this value. */
    val sharedTextRequested = MutableStateFlow<String?>(null)

    /** Independent pitch multiplier (0.50x to 2.00x) applied to both audio players. */
    val playbackPitch = MutableStateFlow(1f)

    /** True while an activity of the app is visible. The system allows a download job to start only then. */
    private val visibleState = MutableStateFlow(false)

    /** The settings of the app (DataStore). The core keeps the server profile and the playback state. */
    lateinit var settings: SettingsRepository
        private set

    private val coverCacheLock = Any()

    @Volatile
    private var coverCacheInstance: DiskCache? = null

    /**
     * The disk cache of the covers. Initialized asynchronously off the main thread in [onCreate]
     * and rebuilt immediately when [AppSettings.cacheLimitMib] changes.
     */
    val coverCache: DiskCache
        get() = coverCacheInstance ?: synchronized(coverCacheLock) {
            coverCacheInstance ?: buildCoverCache(
                settings.settings.value?.cacheLimitMib ?: AppSettings.DEFAULT_CACHE_MIB,
            ).also { coverCacheInstance = it }
        }

    private fun ensureCoverCache(limitMib: Int) {
        val rebuild = synchronized(coverCacheLock) {
            val current = coverCacheInstance
            if (current == null) {
                coverCacheInstance = buildCoverCache(limitMib)
                false
            } else {
                limitMib != AppSettings.DEFAULT_CACHE_MIB
            }
        }
        if (rebuild) {
            updateCoverCacheLimit(limitMib)
        }
    }

    private fun buildCoverCache(limitMib: Int): DiskCache =
        DiskCache.Builder()
            .directory(cacheDir.resolve("covers"))
            .maxSizeBytes(limitMib * BYTES_PER_MIB)
            .build()

    @OptIn(coil3.annotation.DelicateCoilApi::class)
    private fun updateCoverCacheLimit(limitMib: Int) {
        synchronized(coverCacheLock) {
            coverCacheInstance?.shutdown()
            coverCacheInstance = buildCoverCache(limitMib)
        }
        SingletonImageLoader.setUnsafe(newImageLoader(this))
    }

    /**
     * The cache for streamed audio. The limit comes from the settings when the cache is built, at the first stream, so a new limit
     * applies at the next start of the app (OFFLINE_DESIGN.md, section 13.2).
     */
    val audioCache: AudioCache = AudioCache(this) {
        // The settings file is small. The wait is short, and the cache is built once, on the loader thread of the player.
        runBlocking { settings.settings.filterNotNull().first().audioCacheLimitMib }
    }

    /** The scope of the work that belongs to the application and not to a screen. */
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** The OkHttp client of the app, with the rule for plain HTTP. */
    val httpClient by lazy { createHttpClient(core.requestPolicy) }

    /** The OkHttp client for internet radio streams, allowing third-party plain HTTP and redirects. */
    val radioHttpClient by lazy { createRadioHttpClient() }

    private lateinit var audioFocus: AudioFocusController

    override fun onCreate() {
        super.onCreate()
        // The TLS verifier shall be ready before the core starts: the HTTP client of the core creates it at the start.
        TlsVerifier.start(this)
        val paths = AppPaths(
            dataDir = filesDir.resolve("core").path,
            cacheDir = cacheDir.resolve("core").path,
            configDir = filesDir.resolve("config").path,
            downloadDir = filesDir.resolve("downloads").path,
        )
        audioFocus = AudioFocusController(
            context = this,
            onPause = { core.library.pause() },
            onResume = { core.library.resume() },
            onDuck = { ducked ->
                audio.setDucked(ducked)
                secondaryAudio.setDucked(ducked)
            },
        )
        audio = ExoAudioPlayer(
            context = this,
            callFactory = { httpClient },
            radioCallFactory = { radioHttpClient },
            audioCache = audioCache,
            audioFocus = audioFocus,
            onEngineChoice = { playing -> if (playing) core.library.resume() else core.library.pause() },
        )
        secondaryAudio = ExoAudioPlayer(
            context = this,
            callFactory = { httpClient },
            radioCallFactory = { radioHttpClient },
            audioCache = audioCache,
            audioFocus = audioFocus,
            onEngineChoice = { playing -> if (playing) core.library.resume() else core.library.pause() },
        )
        core = CoreSession(
            paths = paths,
            secrets = KeystoreSecretStore(noBackupFilesDir.resolve("secrets")),
            audio = audio,
            secondaryAudio = secondaryAudio,
            discoveryPublisher = NsdGroupPublisher(this),
            discoveryBrowser = NsdGroupBrowser(this),
        )
        settings = SettingsRepository(this)
        scope.launch(Dispatchers.IO) {
            ensureCoverCache(settings.settings.filterNotNull().first().cacheLimitMib)
        }
        networkMeter = NetworkMeter(this, scope)
        // The core keeps one limit and one format, and takes both in one call. The app sends the set for the network that is active now, at the start
        // and at each change of the settings or the network. The core applies it to the next stream request, so the song that plays goes on.
        // The state shows a set only after the core has it, so a stream that starts after a change of the state uses the new set.
        streamQuality = activeStreamQuality(settings.settings.filterNotNull(), networkMeter.metered)
            .onEach { core.library.setStreamQuality(it.maxBitRate, it.format.toCore()) }
            .stateIn(scope, SharingStarted.Eagerly, StreamQuality())
        startOffline(scope)
        startAudioOptions(scope)
        widgetUpdater = PlaybackWidgetUpdater(this, core, scope).also { it.start() }
        visualiser = VisualiserController(
            processors = listOf(audio.analysisProcessor, secondaryAudio.analysisProcessor),
            settingsFlow = settings.settings.filterNotNull().map { it.visualiser },
            playingFlow = core.player.map { it?.playing == true },
            settingsRepo = settings,
            scope = scope,
        ).also { it.start() }
    }

    /**
     * Sends the ReplayGain options, the lyrics setting, and the play modes at each start and at each change. The core keeps none of them (ANDROID_ARCHITECTURE.md, sections 6.4 and 6.5).
     * The core limits the gains and chooses the gain of each song. The player applies what the core gives it.
     */
    private fun startAudioOptions(scope: CoroutineScope) {
        val settingsFlow = settings.settings.filterNotNull()
        scope.launch {
            settingsFlow.map { it.replayGain }.distinctUntilChanged()
                .collect { core.library.setReplayGain(it.mode.toCore(), it.preampDb.toDouble(), it.fallbackDb.toDouble(), it.preventClipping) }
        }
        scope.launch {
            settingsFlow.map { it.lookupOnLrclib }.distinctUntilChanged().collect { core.library.setLookupOnLrclib(it) }
        }
        scope.launch {
            settingsFlow.map { it.scrobbleEnabled }.distinctUntilChanged().collect { core.library.setScrobbleEnabled(it) }
        }
        scope.launch {
            settingsFlow.map { it.privateMode }.distinctUntilChanged().collect { core.library.setPrivateMode(it) }
        }
        scope.launch {
            settingsFlow.map { it.restoreQueue }.distinctUntilChanged().collect { core.library.setRestoreQueue(it) }
        }
        scope.launch {
            settingsFlow.map { it.queueWriteIntervalSeconds }.distinctUntilChanged().collect { core.library.setQueueWriteInterval(it) }
        }
        // The play modes (ANDROID_ARCHITECTURE.md, section 6.5). Each field has its own collector, so a change of one mode sends one command.
        val modes = settingsFlow.map { it.playModes }
        scope.launch { modes.map { it.shuffleStyle }.distinctUntilChanged().collect { core.library.setShuffleStyle(it.toCore()) } }
        scope.launch { modes.map { it.repeatCount }.distinctUntilChanged().collect { core.library.setRepeatCount(it) } }
        scope.launch { modes.map { it.autoContinue }.distinctUntilChanged().collect { core.library.setAutoContinue(it) } }
        scope.launch { modes.map { it.pitchCorrection }.distinctUntilChanged().collect { core.library.setPitchCorrection(it) } }
        scope.launch { settingsFlow.map { it.crossfadeSeconds }.distinctUntilChanged().collect { core.library.setCrossfadeSeconds(it) } }
        scope.launch {
            settingsFlow.map { it.equalizerUserPresets }.distinctUntilChanged()
                .collect { presets -> core.library.setEqualizerUserPresets(presets.map { it.toCore() }) }
        }
        scope.launch {
            settingsFlow.map { it.equalizer }.distinctUntilChanged()
                .collect { eq -> core.library.setEqualizer(eq.toCore()) }
        }
    }

    /**
     * Sends the offline settings at each start (OFFLINE_DESIGN.md, section 14): the default folder, chosen, so the core never asks for a folder.
     * Then it sends the network rule and the limit of the downloads at each change, and starts the job of the downloads.
     * The quality and the manual offline mode come from the settings.
     */
    private fun startOffline(scope: CoroutineScope) {
        DownloadsNotification.createChannel(this)
        val settingsFlow = settings.settings.filterNotNull()
        scope.launch {
            combine(
                settingsFlow.map { it.offlineStorageDir },
                settingsFlow.map { downloadQualityKey(it.downloadFormat, it.downloadBitRate) },
            ) { dir, quality -> dir to quality }
                .distinctUntilChanged()
                .collect { (dir, quality) -> core.library.setOfflineSettings(dir, quality, true) }
        }
        scope.launch {
            core.offlineSettings.filterNotNull().collect { updated ->
                settings.update {
                    if (it.offlineStorageDir == updated.storageDirectory) it else it.copy(offlineStorageDir = updated.storageDirectory)
                }
            }
        }
        scope.launch {
            settingsFlow.map { it.offlineProbeIntervalSeconds }.distinctUntilChanged()
                .collect { core.library.setOfflineProbeInterval((it.toLong().coerceAtLeast(1L) * 1000L).toULong()) }
        }
        scope.launch {
            settingsFlow.map { it.cacheLimitMib }.distinctUntilChanged().drop(1)
                .collect { withContext(Dispatchers.IO) { updateCoverCacheLimit(it) } }
        }
        scope.launch {
            settingsFlow.map { it.audioCacheLimitMib }.distinctUntilChanged().drop(1)
                .collect { withContext(Dispatchers.IO) { audioCache.updateLimit(it) } }
        }
        // The core does not store the manual mode. Apply the saved choice at start and whenever settings change (e.g. reset or backup import).
        scope.launch {
            settingsFlow.map { it.manualOffline }.distinctUntilChanged().collect { manual ->
                if (manual || core.offline.value.kind == OfflineKindView.MANUAL) {
                    core.library.setOfflineMode(manual)
                }
            }
        }
        // A network loss switches immediately to automatic offline mode (unless already offline or in a group).
        scope.launch {
            networkMeter.lost.collect {
                if (core.offline.value.kind == OfflineKindView.ONLINE && core.group.value?.inGroup != true) {
                    core.library.reportNetworkLost()
                }
            }
        }
        // A network that returns ends the automatic offline mode at once. A manual choice stays (OFFLINE_DESIGN.md, section 11).
        scope.launch { networkMeter.returned.collect { if (networkEndsOffline(core.offline.value.kind)) core.library.setOfflineMode(false) } }
        scope.launch {
            combine(settingsFlow.map { it.downloadWifiOnly }, networkMeter.metered, downloadNow) { wifiOnly, metered, now ->
                now || downloadNetworkAllowed(wifiOnly, metered)
            }
                .distinctUntilChanged()
                .collect { core.library.setDownloadNetworkAllowed(it) }
        }
        // "Download now" holds for the network that the user saw. A new network or a change of its rule ends it (OFFLINE_DESIGN.md, section 9.3).
        scope.launch { networkMeter.metered.collect { downloadNow.value = false } }
        scope.launch {
            settingsFlow.map { it.downloadLimitGib }.distinctUntilChanged()
                .collect { core.library.setDownloadLimit(it.toLong() * BYTES_PER_MIB * MIB_PER_GIB) }
        }
        registerActivityLifecycleCallbacks(object : ActivityLifecycleCallbacks {
            private var started = 0
            override fun onActivityStarted(activity: Activity) { visibleState.value = ++started > 0 }
            override fun onActivityStopped(activity: Activity) { visibleState.value = --started > 0 }
            override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) = Unit
            override fun onActivityResumed(activity: Activity) = Unit
            override fun onActivityPaused(activity: Activity) = Unit
            override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) = Unit
            override fun onActivityDestroyed(activity: Activity) = Unit
        })
        offlineJobs = OfflineJobScheduler(this, scope, core.downloads, visibleState, combine(settingsFlow.map { it.downloadWifiOnly }, downloadNow) { wifiOnly, now -> wifiOnly && !now })
    }

    /** Sign out: the core forgets the server and its downloads, and the audio cache loses its songs (OFFLINE_DESIGN.md, section 14). */
    fun signOut() {
        core.forgetServer()
        scope.launch(Dispatchers.IO) { audioCache.clear() }
    }

    /** Let the downloads use the metered network once, with the setting "Download only on Wi-Fi" unchanged (OFFLINE_DESIGN.md, section 9.3). */
    fun downloadNow() {
        downloadNow.value = true
    }

    /** Choose or leave the manual offline mode. The choice is saved, and the core gets it at once. "Go online" and the switch use it. */
    fun setWorkOffline(on: Boolean) {
        settings.update { it.copy(manualOffline = on) }
        core.library.setOfflineMode(on)
    }

    /** Sets the independent pitch multiplier on both audio players. */
    fun setPlaybackPitch(pitch: Float) {
        val clamped = pitch.coerceIn(MIN_PITCH, MAX_PITCH)
        playbackPitch.value = clamped
        audio.setPitch(clamped)
        secondaryAudio.setPitch(clamped)
    }

    /** The covers go through [httpClient], so the rule for plain HTTP applies to them. The cache has covers only. */
    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context)
            .components {
                add(CoverInterceptor(core))
                add(OkHttpNetworkFetcherFactory(callFactory = { httpClient }))
            }
            .diskCache { coverCache }
            .build()

    private companion object {
        const val BYTES_PER_MIB = 1024L * 1024L
        const val MIB_PER_GIB = 1024L
        const val MIN_PITCH = 0.50f
        const val MAX_PITCH = 2.00f
    }
}
