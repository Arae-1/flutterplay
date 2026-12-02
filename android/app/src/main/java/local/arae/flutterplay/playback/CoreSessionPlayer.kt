// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.net.Uri
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer.MediaItemData
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.ForwardingSimpleBasePlayer
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import local.arae.flutterplay.core.PlayerView
import local.arae.flutterplay.core.SongRow
import local.arae.flutterplay.data.CoreSession

/**
 * The player that the `MediaSession` of the [PlaybackService] controls (ANDROID_ARCHITECTURE.md, section 6.2).
 *
 * The core holds the queue and the play state. So this player forwards the reads to ExoPlayer, and it sends every command
 * (play, pause, next, previous, seek) to the core, also the calls that Media3 makes by itself. It replaces the commands that the
 * session offers to the controllers: a controller cannot change the media items, the modes, or the speed of ExoPlayer.
 * The title, the artist, and the cover of the song come from the queue of the core, because the media items of ExoPlayer have
 * only a token and an address.
 *
 * One object lives as long as the application. The constructor adds a listener to ExoPlayer, and only `release` removes it,
 * and `release` would release ExoPlayer. So the object is never released. The sessions come and go with the service.
 */
@OptIn(UnstableApi::class)
class CoreSessionPlayer(exo: Player, private val core: CoreSession) : ForwardingSimpleBasePlayer(exo) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    /** What the state needs from the core. The flow below keeps it current and asks for a new state at each change. */
    private data class Facts(
        val song: SongRow? = null,
        val hasNext: Boolean = false,
        val player: PlayerView? = null,
    )

    private var facts = Facts()

    init {
        val current = core.player
            .map { Triple(it?.currentEntryId ?: 0uL, it?.hasNext == true, it) }
            .distinctUntilChanged { a, b ->
                a.first == b.first &&
                    a.second == b.second &&
                    a.third?.playing == b.third?.playing &&
                    a.third?.loading == b.third?.loading &&
                    a.third?.durationMs == b.third?.durationMs
            }
        scope.launch {
            combine(current, core.queue) { (entryId, hasNext, player), rows ->
                Facts(rows.firstOrNull { it.entryId == entryId }?.song, hasNext, player)
            }.distinctUntilChanged().collect {
                facts = it
                invalidateState()
            }
        }
    }

    override fun getState(): State {
        val base = super.getState()
        val p = facts.player
        val hasCurrent = p != null && p.currentEntryId != 0uL
        val commands = Player.Commands.Builder()
            .apply {
                OFFERED_COMMANDS.filter(base.availableCommands::contains).forEach(::add)
                // When crossfade alternates onto the secondary deck, the wrapped primary player is idle,
                // so advertise Previous and Seek from core playback state rather than primary ExoPlayer alone.
                if (hasCurrent) {
                    addAll(Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
                    if (p.durationMs > 0L) add(Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM)
                }
                // ExoPlayer offers "next" only when the next file is loaded. The core knows the next song by itself.
                if (facts.hasNext) addAll(Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
            }
            .build()
        val primaryInactive = p != null &&
            p.currentEntryId != 0uL &&
            (base.playbackState == Player.STATE_IDLE || base.playlist.isEmpty() || (p.playing && !base.playWhenReady))
        val builder = base.buildUpon().setAvailableCommands(commands)
        if (primaryInactive && p != null) {
            val metadata = facts.song?.let(::metadataOf) ?: MediaMetadata.EMPTY
            val durationUs = if (p.durationMs > 0L) p.durationMs * MICROSECONDS_PER_MILLISECOND else C.TIME_UNSET
            val item = MediaItemData.Builder(p.currentEntryId.toString())
                .setDurationUs(durationUs)
                .setMediaMetadata(metadata)
                .build()
            builder
                .setPlaylist(listOf(item))
                .setCurrentMediaItemIndex(0)
                .setPlaybackState(if (p.loading) Player.STATE_BUFFERING else Player.STATE_READY)
                .setPlayWhenReady(p.playing, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                .setContentPositionMs {
                    if (!p.playing || p.positionClockNs == 0L) {
                        p.positionMs.coerceAtLeast(0L)
                    } else {
                        val elapsedMs = (SystemClock.elapsedRealtimeNanos() - p.positionClockNs).coerceAtLeast(0L) / NANOSECONDS_PER_MILLISECOND
                        (p.positionMs + elapsedMs).coerceAtLeast(0L)
                    }
                }
        } else {
            builder.setPlaylist(base.timeline, base.currentTracks, facts.song?.let(::metadataOf))
        }
        return builder.build()
    }

    override fun handleSetMediaItems(
        mediaItems: List<MediaItem>,
        startIndex: Int,
        startPositionMs: Long,
    ): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        if (playWhenReady) core.library.resume() else core.library.pause()
        return Futures.immediateVoidFuture()
    }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        when (seekCommand) {
            Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> core.library.next()
            Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> core.library.previous()
            Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM -> if (positionMs >= 0) core.library.seek(positionMs)
        }
        return Futures.immediateVoidFuture()
    }

    private companion object {
        const val MICROSECONDS_PER_MILLISECOND = 1000L
        const val NANOSECONDS_PER_MILLISECOND = 1_000_000L

        /** The commands that a controller can use. The others would change ExoPlayer behind the back of the core. */
        val OFFERED_COMMANDS = intArrayOf(
            Player.COMMAND_PLAY_PAUSE,
            Player.COMMAND_SET_MEDIA_ITEM,
            Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
            Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
            Player.COMMAND_GET_TIMELINE,
            Player.COMMAND_GET_METADATA,
            Player.COMMAND_GET_TRACKS,
            Player.COMMAND_GET_AUDIO_ATTRIBUTES,
        )
    }
}

/** The scheme of the cover address in the metadata. The address has the id of the cover and no login token: other apps can read it. */
internal const val COVER_URI_SCHEME = "flutterplay-cover"

private fun metadataOf(song: SongRow): MediaMetadata =
    MediaMetadata.Builder()
        .setTitle(song.title)
        .setArtist(song.artistName)
        .setAlbumTitle(song.albumName)
        .setTrackNumber(song.trackNumber.takeIf { it > 0 })
        .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
        .setIsPlayable(true)
        .setIsBrowsable(false)
        .setArtworkUri(song.coverArtId.takeIf { it.isNotEmpty() }?.let { Uri.fromParts(COVER_URI_SCHEME, it, null) })
        .build()
