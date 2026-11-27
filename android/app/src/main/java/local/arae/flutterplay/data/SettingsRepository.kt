// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.core.handlers.ReplaceFileCorruptionHandler
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

// One DataStore for the file `settings`: the delegate gives one instance for each process.
private val Context.settingsDataStore: DataStore<Preferences> by preferencesDataStore(
    name = "settings",
    // A damaged file gives the defaults. The settings are small and the user can set them again.
    corruptionHandler = ReplaceFileCorruptionHandler { emptyPreferences() },
)

/**
 * The settings of the app in DataStore (preferences). The `Application` owns the only instance.
 * [settings] is `null` until DataStore has read the file. A write goes through [update]: the new value shows in [settings]
 * when DataStore has saved it, so every screen sees the same value.
 */
class SettingsRepository(context: Context) {
    private val store = context.applicationContext.settingsDataStore
    // One thread at a time, so two quick changes reach DataStore in the order of the calls.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO.limitedParallelism(1))

    val settings: StateFlow<AppSettings?> = store.data
        .map(SettingsKeys::read)
        .stateIn(scope, SharingStarted.Eagerly, null)

    /**
     * Change the settings with [transform]. The call returns at once. The job ends when DataStore has written the change.
     * The write lives in the scope of the application, so it ends also when the screen that started it closes.
     */
    fun update(transform: (AppSettings) -> AppSettings): Job = scope.launch {
        store.edit { preferences -> SettingsKeys.write(preferences, transform(SettingsKeys.read(preferences))) }
    }
}
