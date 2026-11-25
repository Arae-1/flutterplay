// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import android.app.Application
import local.arae.araeplay.core.AppPaths
import local.arae.araeplay.data.CoreSession
import local.arae.araeplay.data.KeystoreSecretStore
import local.arae.araeplay.network.createHttpClient
import local.arae.araeplay.platform.TlsVerifier

/** Owns the core. The activity and the services (milestone A6) use the same object. */
class AraeplayApplication : Application() {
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
}
