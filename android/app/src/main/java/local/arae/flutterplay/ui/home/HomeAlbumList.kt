// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.home

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import local.arae.flutterplay.core.AlbumListKind
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.data.CoreSession

/**
 * An album list that the server makes (recently played, frequently played, random, newest). The core keeps the last answer,
 * so the list shows at once. Then the core asks the server when the answer is old.
 */
class HomeAlbumList(private val core: CoreSession, private val kind: AlbumListKind) {
    var albums: List<AlbumRow> by mutableStateOf(emptyList())
        private set

    /** The list was read once. Before that, an empty list is not an empty answer. */
    var loaded: Boolean by mutableStateOf(false)
        private set

    /** The server did not answer the last request. The list shows the last answer that the core has. */
    var failed: Boolean by mutableStateOf(false)
        private set

    private var loadedMode = false

    /** Read the list. [force] asks the server even when the answer of the core is young (the user pulled down or pressed refresh). */
    suspend fun load(force: Boolean) {
        // Offline mode shows the albums that are on the device only, so a change of the mode reads the list of the core again.
        val mode = core.playableOnly.value
        if (!loaded || mode != loadedMode) {
            loadedMode = mode
            runCatching { core.library.homeAlbums(kind) }.onSuccess { albums = it }
        }
        runCatching { core.library.refreshHomeAlbums(kind, force) }
            .onSuccess { fresh ->
                fresh?.let { albums = it }
                failed = false
            }
            .onFailure { error ->
                if (error is CancellationException) throw error
                failed = true
            }
        loaded = true
    }
}
