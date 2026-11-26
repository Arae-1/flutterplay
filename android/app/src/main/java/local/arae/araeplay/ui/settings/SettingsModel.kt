// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.settings

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import coil3.SingletonImageLoader
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import local.arae.araeplay.AraeplayApplication
import local.arae.araeplay.data.AppSettings

/** The actions of the Settings screens: the changes of the settings, the cover cache, the plain HTTP confirmation, and the sign out. */
class SettingsModel(private val app: AraeplayApplication) : ViewModel() {
    /** The size of the cover cache in bytes. `null` until it is read. */
    var cacheBytes: Long? by mutableStateOf(null)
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

    /** Delete the saved server, the password, and the cache of the core. The sign-in screen shows next. */
    fun signOut() = app.core.forgetServer()
}
