// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import android.os.SystemClock
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.LaunchedEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.data.CoreSession

/**
 * What the lists need to know about the playback: the song that plays now and the shuffle mode.
 * The values change rarely. The position is not here: it changes four times each second (see [rememberPositionMs]).
 */
data class PlaybackFacts(
    /** The id of the song that plays now. Null when no song is loaded. */
    val currentSongId: String? = null,
    val playing: Boolean = false,
    val shuffle: Boolean = false,
)

val LocalPlaybackFacts = compositionLocalOf { PlaybackFacts() }

/** The commands of the playback for the screens. Each command goes to the core. */
@Stable
class PlaybackActions(
    private val core: CoreSession,
    private val scope: CoroutineScope,
    /** Runs the playback after the user answered the question for the permission to show notifications (the first time only). */
    private val beforePlayback: (proceed: () -> Unit) -> Unit,
    /** Opens the picker of a playlist for the songs. */
    val pickPlaylist: (songIds: List<String>) -> Unit,
) {
    /** Replace the queue with a list (an album, an artist, all songs) and play the song at [row]. */
    fun playList(filter: ListFilter, row: Int = 0, sourceLabel: String? = null) {
        beforePlayback {
            core.setPlayingFrom(sourceLabel)
            scope.launch { runCatching { core.library.playList(core.visible(filter), row) } }
        }
    }

    /** Turn the shuffle mode on, replace the queue with a list, and play a random song of the list. */
    fun shuffleList(filter: ListFilter, sourceLabel: String? = null) {
        beforePlayback {
            core.setPlayingFrom(sourceLabel)
            scope.launch { runCatching { core.library.shuffleList(core.visible(filter)) } }
        }
    }

    fun playSongs(songIds: List<String>, start: Int, sourceLabel: String? = null) = beforePlayback {
        core.setPlayingFrom(sourceLabel)
        core.library.playSongs(songIds, start.toUInt())
    }

    /** Replace the queue with the song and the songs that the server gives as similar songs. The core sends a message when it cannot. */
    fun playSimilar(songId: String, sourceLabel: String? = null) {
        beforePlayback {
            core.setPlayingFrom(sourceLabel)
            core.playSimilar(songId)
        }
    }

    /** Fetch all song IDs for a list and open the playlist picker. */
    fun pickListPlaylist(filter: ListFilter) {
        scope.launch {
            val ids = runCatching { core.library.songIds(core.visible(filter)) }.getOrDefault(emptyList())
            if (ids.isNotEmpty()) pickPlaylist(ids)
        }
    }

    /** Replace the queue with songs from [filters] and start playing from the beginning. */
    fun playFilters(filters: List<ListFilter>, sourceLabel: String? = null) {
        if (filters.isEmpty()) return
        scope.launch {
            val ids = runCatching {
                filters.flatMap { core.library.songIds(core.visible(it)) }
            }.getOrDefault(emptyList())
            if (ids.isNotEmpty()) playSongs(ids, 0, sourceLabel = sourceLabel)
        }
    }

    /** Insert songs from [filters] next in the queue. */
    fun playNextFilters(filters: List<ListFilter>) {
        if (filters.isEmpty()) return
        scope.launch {
            val ids = runCatching {
                filters.flatMap { core.library.songIds(core.visible(it)) }
            }.getOrDefault(emptyList())
            if (ids.isNotEmpty()) playNext(ids)
        }
    }

    /** Append songs from [filters] to the queue. */
    fun addToQueueFilters(filters: List<ListFilter>) {
        if (filters.isEmpty()) return
        scope.launch {
            val ids = runCatching {
                filters.flatMap { core.library.songIds(core.visible(it)) }
            }.getOrDefault(emptyList())
            if (ids.isNotEmpty()) addToQueue(ids)
        }
    }

    /** Fetch all song IDs for [filters] and open the playlist picker. */
    fun pickPlaylistFilters(filters: List<ListFilter>) {
        if (filters.isEmpty()) return
        scope.launch {
            val ids = runCatching {
                filters.flatMap { core.library.songIds(core.visible(it)) }
            }.getOrDefault(emptyList())
            if (ids.isNotEmpty()) pickPlaylist(ids)
        }
    }

    fun playNext(songIds: List<String>) = core.library.queuePlayNext(songIds)

    fun addToQueue(songIds: List<String>) = core.library.queueAppend(songIds)

    fun setFavourite(kind: MarkKind, id: String, favourite: Boolean) = core.library.setFavourite(kind, id, favourite)

    fun setShuffle(shuffle: Boolean) = core.library.setShuffle(shuffle)
}

val LocalPlaybackActions = staticCompositionLocalOf<PlaybackActions> { error("The shell of the app sets the playback actions.") }

/**
 * The state of the player without [PlayerView.positionMs] and [PlayerView.positionClockNs], so screens that do not show
 * the position do not recompose four times each second.
 */
@Composable
fun rememberStablePlayer(core: CoreSession): State<PlayerView?> {
    val flow = remember(core) {
        core.player.map { it?.withoutPosition() }.distinctUntilChanged()
    }
    return flow.collectAsStateWithLifecycle(initialValue = core.player.value?.withoutPosition())
}

private fun PlayerView.withoutPosition(): PlayerView = copy(positionMs = 0L, positionClockNs = 0L)

/**
 * The position of the song in milliseconds. The state changes four times each second while the song plays.
 * The caller reads the state in a draw block or in a small composable, so the rest of the screen does not recompose.
 */
@Composable
fun rememberPositionMs(core: CoreSession): State<Long> {
    val position = remember { mutableLongStateOf(0L) }
    LaunchedEffect(core) {
        fun resolve() {
            val sample = core.player.value?.positionNow() ?: 0L
            position.longValue = core.seekHold.shown(sample, SystemClock.elapsedRealtimeNanos())
        }
        // A seek shows its target at once, not at the next step.
        launch { snapshotFlow { core.seekHold.target }.collect { resolve() } }
        while (true) {
            resolve()
            delay(POSITION_STEP_MS)
        }
    }
    return position
}

/** The position now: the last sample, moved forward by the time since the sample while the song plays. */
fun PlayerView.positionNow(nowNs: Long = SystemClock.elapsedRealtimeNanos()): Long =
    extrapolatePosition(positionMs, positionClockNs, nowNs, playing, speed, durationMs)

/**
 * The position of a sample, moved forward to [nowNs]. The player sends a sample every [SAMPLE_STEP_MS] while the song plays.
 * The core marks the song as playing before the player sends the first sample after a pause. At that moment the sample is from
 * before the pause. The function moves a sample forward only while it is fresh. An old sample keeps its position, so the
 * progress of the pill does not jump over the length of the pause.
 */
internal fun extrapolatePosition(
    positionMs: Long,
    clockNs: Long,
    nowNs: Long,
    playing: Boolean,
    speed: Double,
    durationMs: Long,
): Long {
    val ageMs = (nowNs - clockNs) / NANOSECONDS_PER_MILLISECOND
    val elapsedMs = if (playing && clockNs != 0L && ageMs in 0..MAX_SAMPLE_AGE_MS) (ageMs * speed).toLong() else 0L
    val position = positionMs + elapsedMs
    return if (durationMs > 0) position.coerceAtMost(durationMs) else position
}

private const val POSITION_STEP_MS = 250L

/** The step of the position samples of the player (`ExoAudioPlayer`). */
private const val SAMPLE_STEP_MS = 250L
private const val MAX_SAMPLE_AGE_MS = 3 * SAMPLE_STEP_MS
private const val NANOSECONDS_PER_MILLISECOND = 1_000_000L
