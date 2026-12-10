// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.settings

import android.net.Uri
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
import local.arae.flutterplay.R
import local.arae.flutterplay.data.AppSettings
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.LogExporter
import local.arae.flutterplay.data.SettingsRestoreResult
import local.arae.flutterplay.data.parseSettingsBackup
import local.arae.flutterplay.data.toBackupJson

/** A selectable offline storage location on the device. */
data class StorageLocationOption(val label: String, val path: String)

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

    fun resetAppearance() = change { it.resetAppearance() }
    fun resetBottomBar() = change { it.resetBottomBar() }
    fun resetHomeGrid() = change { it.resetHomeGrid() }
    fun resetNowPlaying() = change { it.resetNowPlaying() }
    fun resetVisualiser() = change { it.copy(visualiser = VisualiserSettings()) }
    fun resetPlayback() = change { it.resetPlayback() }
    fun resetDownloads() = change { it.resetDownloads() }
    fun resetData() = change { it.resetData() }

    /** Returns internal and external app storage locations available for offline downloads. */
    fun storageLocations(): List<StorageLocationOption> = buildList {
        val internalPath = app.filesDir.resolve("core/offline").path
        add(StorageLocationOption(app.getString(R.string.settings_dl_folder_internal), internalPath))
        val externals = app.getExternalFilesDirs(null).filterNotNull()
        externals.forEachIndexed { index, dir ->
            val path = dir.resolve("offline").path
            val label = if (externals.size == 1) {
                app.getString(R.string.settings_dl_folder_external)
            } else {
                app.getString(R.string.settings_dl_folder_external_n, index + 1)
            }
            add(StorageLocationOption(label, path))
        }
    }

    fun changeStorageDirectory(directory: String) = app.core.library.changeStorageDirectory(directory)

    fun cancelStorageMove() = app.core.library.cancelStorageMove()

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

    /** Ask the server to scan its library for changes and sync the whole library. */
    fun rescanNow() = app.core.library.rescanLibrary()

    /** Return to the sign-in screen while keeping the profile and cache. */
    fun signInAgain() = app.core.signInAgain()

    /** Delete the saved server, the password, the cache of the core, and the audio cache. The sign-in screen shows next. */
    fun signOut() = app.signOut()

    /** Writes the current [AppSettings] as JSON to [uri] and posts snackbar feedback. */
    fun exportSettings(uri: Uri) {
        viewModelScope.launch {
            val current = app.settings.settings.value ?: AppSettings()
            val ok = withContext(Dispatchers.IO) {
                runCatching {
                    app.contentResolver.openOutputStream(uri)?.use { out ->
                        out.write(current.toBackupJson().toByteArray(Charsets.UTF_8))
                        out.flush()
                    } ?: error("Cannot open output stream")
                }.isSuccess
            }
            app.core.postMessage(
                app.getString(if (ok) R.string.settings_backup_exported else R.string.settings_backup_export_failed),
            )
        }
    }

    /** Reads and validates a settings backup JSON from [uri], applying it if valid. */
    fun importSettings(uri: Uri) {
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    app.contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() }
                        ?: error("Cannot open input stream")
                }.fold(
                    onSuccess = { parseSettingsBackup(it) },
                    onFailure = { null },
                )
            }
            when (result) {
                is SettingsRestoreResult.Success -> {
                    app.settings.update { current ->
                        result.settings.copy(
                            notificationAsked = current.notificationAsked,
                            offlineStorageDir = current.offlineStorageDir,
                        )
                    }.join()
                    app.core.postMessage(app.getString(R.string.settings_backup_imported))
                }
                else -> app.core.postMessage(app.getString(R.string.settings_backup_import_invalid))
            }
        }
    }

    /** Collects redacted diagnostic logs and writes them to [uri]. */
    fun exportLogs(uri: Uri) {
        viewModelScope.launch {
            val ok = withContext(Dispatchers.IO) {
                LogExporter.exportLogsToUri(app, uri)
            }
            app.core.postMessage(
                app.getString(if (ok) R.string.settings_logs_exported else R.string.settings_logs_export_failed),
            )
        }
    }
}
