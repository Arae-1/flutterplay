// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import android.app.Application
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
import local.arae.araeplay.platform.TlsVerifier

/**
 * Owns the core. The activity and the services (milestone A6) use the same object.
 * The image loader of the app (Coil) loads the covers through the OkHttp client of the app.
 */
class AraeplayApplication : Application(), SingletonImageLoader.Factory {
    lateinit var core: CoreSession
        private set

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
        core = CoreSession(paths, KeystoreSecretStore(noBackupFilesDir.resolve("secrets")))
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
