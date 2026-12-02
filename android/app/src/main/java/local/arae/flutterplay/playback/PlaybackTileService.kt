// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.content.Intent
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.R
import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.QueueRow

/**
 * Pure display state for the Quick Settings playback tile.
 */
data class PlaybackTileDisplay(
    val active: Boolean,
    val label: String,
    val subtitle: String,
)

/**
 * Localized fallback strings used when formatting [PlaybackTileDisplay].
 */
data class PlaybackTileLabels(
    val defaultLabel: String,
    val idleSubtitle: String,
    val unknownTitle: String,
    val unknownArtist: String,
)

/**
 * Derives [PlaybackTileDisplay] from the core's current [player] and [queue].
 * The tile is active only while audio is playing, and shows the current song title and artist in its subtitle.
 */
fun resolvePlaybackTileDisplay(
    player: PlayerView?,
    queue: List<QueueRow>,
    labels: PlaybackTileLabels,
): PlaybackTileDisplay {
    val song = if (player != null && player.currentEntryId != 0uL) {
        queue.firstOrNull { it.entryId == player.currentEntryId }?.song
    } else {
        null
    }
    return if (song != null) {
        val title = song.title.ifBlank { labels.unknownTitle }
        val artist = song.artistName.ifBlank { labels.unknownArtist }
        PlaybackTileDisplay(
            active = player?.playing == true,
            label = labels.defaultLabel,
            subtitle = "$title · $artist",
        )
    } else {
        PlaybackTileDisplay(
            active = false,
            label = labels.defaultLabel,
            subtitle = labels.idleSubtitle,
        )
    }
}

/**
 * Quick Settings tile that reflects current playback state and toggles play/pause on tap.
 */
class PlaybackTileService : TileService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var listeningJob: Job? = null

    override fun onStartListening() {
        super.onStartListening()
        val app = applicationContext as FlutterplayApplication
        val labels = PlaybackTileLabels(
            defaultLabel = getString(R.string.tile_playback_label),
            idleSubtitle = getString(R.string.tile_playback_idle),
            unknownTitle = getString(R.string.widget_unknown_title),
            unknownArtist = getString(R.string.widget_unknown_artist),
        )
        listeningJob?.cancel()
        listeningJob = scope.launch {
            combine(app.core.player, app.core.queue) { player, queue ->
                resolvePlaybackTileDisplay(player, queue, labels)
            }
                .distinctUntilChanged()
                .collect { display ->
                    val tile = qsTile ?: return@collect
                    tile.state = if (display.active) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
                    tile.label = display.label
                    tile.subtitle = display.subtitle
                    tile.updateTile()
                }
        }
    }

    override fun onStopListening() {
        listeningJob?.cancel()
        listeningJob = null
        super.onStopListening()
    }

    override fun onClick() {
        super.onClick()
        val app = applicationContext as FlutterplayApplication
        val playing = app.core.player.value?.playing == true
        if (playing) {
            app.core.library.pause()
        } else if (app.core.queue.value.isNotEmpty()) {
            if (app.playbackSessionToken == null) {
                runCatching {
                    startForegroundService(Intent(this, PlaybackService::class.java))
                }
            }
            app.core.library.resume()
        }
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }
}
