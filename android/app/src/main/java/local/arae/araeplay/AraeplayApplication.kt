// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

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
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import local.arae.araeplay.core.AppPaths
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.data.KeystoreSecretStore
import local.arae.araeplay.data.SettingsRepository
import local.arae.araeplay.data.StreamQuality
import local.arae.araeplay.data.activeStreamQuality
import local.arae.araeplay.data.toCore
import local.arae.araeplay.network.NetworkMeter
import local.arae.araeplay.network.createHttpClient
import local.arae.araeplay.playback.CoreSessionPlayer
import local.arae.araeplay.playback.ExoAudioPlayer
import local.arae.araeplay.platform.TlsVerifier

/**
 * Owns the core. The activity and the services (milestone A6) use the same object.
 * The image loader of the app (Coil) loads the covers through the OkHttp client of the app.
 */
class AraeplayApplication : Application(), SingletonImageLoader.Factory {
    lateinit var core: CoreSession
        private set

    /**
     * The audio engine of the core. The application owns it, so the playback does not depend on an activity
     * (ANDROID_ARCHITECTURE.md, section 6.2).
     */
    lateinit var audio: ExoAudioPlayer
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

    /** The maximum bit rate and the format that apply now: the set of the settings for the network that is active. */
    lateinit var streamQuality: StateFlow<StreamQuality>
        private set

    /** The settings of the app (DataStore). The core keeps the server profile and the playback state. */
    lateinit var settings: SettingsRepository
        private set

    /**
     * The disk cache of the covers. The size limit comes from the settings when the cache is built, so a new limit applies at the next
     * start of the app: the limit of a built cache cannot change (`DiskCache.maxSize` is read only).
     */
    val coverCache: DiskCache by lazy {
        // The settings file is small. The wait is short, and the cache is built once.
        val limitMib = runBlocking { settings.settings.filterNotNull().first().cacheLimitMib }
        DiskCache.Builder()
            .directory(cacheDir.resolve("covers"))
            .maxSizeBytes(limitMib * BYTES_PER_MIB)
            .build()
    }

    /** The OkHttp client of the app, with the rule for plain HTTP. */
    val httpClient by lazy { createHttpClient(core.requestPolicy) }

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
        audio = ExoAudioPlayer(
            context = this,
            callFactory = { httpClient },
            onEngineChoice = { playing -> if (playing) core.library.resume() else core.library.pause() },
        )
        core = CoreSession(paths, KeystoreSecretStore(noBackupFilesDir.resolve("secrets")), audio)
        settings = SettingsRepository(this)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        networkMeter = NetworkMeter(this, scope)
        // The core keeps one maximum bit rate and one format. The app sends the set for the network that is active now, at the start
        // and at each change of the settings or the network. The core applies it to the next stream request, so the song that plays goes on.
        // The state shows a set only after the core has it, so a stream that starts after a change of the state uses the new set.
        streamQuality = activeStreamQuality(settings.settings.filterNotNull(), networkMeter.metered)
            .onEach {
                core.library.setMaxStreamBitRate(it.maxBitRate)
                core.library.setStreamFormat(it.format.toCore())
            }
            .stateIn(scope, SharingStarted.Eagerly, StreamQuality())
    }

    /** The covers go through [httpClient], so the rule for plain HTTP applies to them. The cache has covers only. */
    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { httpClient })) }
            .diskCache { coverCache }
            .build()

    private companion object {
        const val BYTES_PER_MIB = 1024L * 1024L
    }
}
