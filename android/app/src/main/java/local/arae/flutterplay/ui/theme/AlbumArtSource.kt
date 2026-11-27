// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.common.loadCoverBitmap

/** The size that the app asks the server for when it reads the colours of a cover. */
private const val COLOUR_COVER_PX = 128

/**
 * The pixels of the cover of the song that plays now, for the colour source "Album art". The call loads the cover only while [enabled].
 * While the cover of a new song loads, the pixels of the old cover stay, so the colours do not jump to the default and back.
 * The value is `null` when no song plays or the cover does not load.
 */
@Composable
fun rememberCurrentCoverPixels(core: CoreSession, enabled: Boolean): CoverPixels? {
    val context = LocalContext.current
    val player = core.player.collectAsStateWithLifecycle()
    val queue = core.queue.collectAsStateWithLifecycle()
    val coverId by remember {
        derivedStateOf {
            val entryId = player.value?.currentEntryId ?: 0uL
            queue.value.firstOrNull { it.entryId == entryId }?.song?.coverArtId.orEmpty()
        }
    }
    var pixels by remember { mutableStateOf<CoverPixels?>(null) }
    LaunchedEffect(coverId, enabled) {
        if (!enabled || coverId.isEmpty()) {
            pixels = null
            return@LaunchedEffect
        }
        pixels = withContext(Dispatchers.Default) {
            try {
                CoverPixels.fromBitmap(loadCoverBitmap(context, core, coverId, COLOUR_COVER_PX))
            } catch (error: CancellationException) {
                throw error
            } catch (_: Exception) {
                null
            }
        }
    }
    return pixels
}
