// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import android.app.Application
import android.media.session.MediaSession
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.disk.DiskCache
import coil3.disk.directory
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import local.arae.araeplay.core.AppPaths
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.data.KeystoreSecretStore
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
    }

    /** The covers go through [httpClient], so the rule for plain HTTP applies to them. The cache has covers only. */
    override fun newImageLoader(context: PlatformContext): ImageLoader =
        ImageLoader.Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { httpClient })) }
            .diskCache {
                DiskCache.Builder()
                    .directory(cacheDir.resolve("covers"))
                    .maxSizeBytes(COVER_CACHE_BYTES)
                    .build()
            }
            .build()

    private companion object {
        const val COVER_CACHE_BYTES = 128L * 1024 * 1024
    }
}
