// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import coil3.SingletonImageLoader
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.data.AppSettings

/** The actions of the Settings screens: the changes of the settings, the cover cache, the plain HTTP confirmation, and the sign out. */
class SettingsModel(private val app: FlutterplayApplication) : ViewModel() {
    /** The size of the cover cache in bytes. `null` until it is read. */
    var cacheBytes: Long? by mutableStateOf(null)
        private set

    /** The size of the audio cache in bytes. `null` until it is read. */
    var audioCacheBytes: Long? by mutableStateOf(null)
        private set

    /** Change the settings. The new values show in every screen as soon as DataStore has saved them. */
    fun change(transform: (AppSettings) -> AppSettings) {
        app.settings.update(transform)
    }

    /** Choose or leave the manual offline mode. The choice is saved, and the core gets it at once. */
    fun setWorkOffline(on: Boolean) = app.setWorkOffline(on)

    fun refreshCacheSize() {
        viewModelScope.launch { cacheBytes = withContext(Dispatchers.IO) { app.coverCache.size } }
    }

    fun refreshAudioCacheSize() {
        viewModelScope.launch { audioCacheBytes = withContext(Dispatchers.IO) { app.audioCache.usedBytes } }
    }

    /** Delete the songs of the audio cache. A song that plays from the cache goes on: the player has its bytes or reads them again from the server. */
    fun clearAudioCache() {
        viewModelScope.launch {
            withContext(Dispatchers.IO) { app.audioCache.clear() }
            refreshAudioCacheSize()
        }
    }

    /** Delete the covers of the disk cache and of the memory cache. The core has no call for its own cache. */
    fun clearCache() {
        viewModelScope.launch {
            withContext(Dispatchers.IO) {
                app.coverCache.clear()
                SingletonImageLoader.get(app).memoryCache?.clear()
            }
            refreshCacheSize()
        }
    }

    /** Remove the confirmation of the plain HTTP address. The core ends the session, and the sign-in screen asks again. */
    fun revokePlainHttp() = app.core.library.revokePlainHttp()

    /** Sync the whole library from the server. */
    fun syncNow() = app.core.library.refreshLibrary(force = true)

    /** Return to the sign-in screen while keeping the profile and cache. */
    fun signInAgain() = app.core.signInAgain()

    /** Delete the saved server, the password, the cache of the core, and the audio cache. The sign-in screen shows next. */
    fun signOut() = app.signOut()
}
