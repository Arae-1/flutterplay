// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.okhttp.OkHttpDataSource
import java.util.concurrent.ConcurrentHashMap
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.PlayerMessage
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import local.arae.flutterplay.core.EngineStateView
import local.arae.flutterplay.core.EqSettingsView
import local.arae.flutterplay.core.ForeignAudioPlayer
import local.arae.flutterplay.core.LoadSpec
import local.arae.flutterplay.core.NextTrackSpec
import local.arae.flutterplay.core.PlayerEventSink
import okhttp3.Call

/**
 * The audio engine of the core on Media3 ExoPlayer (ANDROID_ARCHITECTURE.md, section 6.1).
 *
 * The core calls the methods from a thread of its own. Each method posts its work to the main thread, where ExoPlayer lives,
 * and returns at once. The events go to the [PlayerEventSink] from the main thread, never from inside a call of the core.
 *
 * ExoPlayer is created at the first load, so the HTTP client (it needs the core) exists by then. The object belongs to the
 * `Application`, not to an activity. The `PlaybackService` of milestone A6 builds its `MediaSession` around [player].
 *
 * [onEngineChoice] reports a pause or a resume that ExoPlayer made by itself (audio focus, headphones unplugged).
 * The `PlayerEvents` trait of the core has no event for it, so the owner sends the matching command to the core.
 */
@OptIn(UnstableApi::class)
class ExoAudioPlayer(
    private val context: Context,
    private val callFactory: () -> Call.Factory,
    private val radioCallFactory: () -> Call.Factory = callFactory,
    private val audioCache: AudioCache,
    private val audioFocus: AudioFocusController? = null,
    private val onEngineChoice: (playing: Boolean) -> Unit,
) : ForeignAudioPlayer {
    private val handler = Handler(Looper.getMainLooper())

    @Volatile
    private var sink: PlayerEventSink? = null

    private val radioUrls = ConcurrentHashMap.newKeySet<String>()

    // The processors of the audio sink: 10-band EQ, ReplayGain, and real-time spectrum analysis.
    private val eqProcessor = EqAudioProcessor()
    private val gainProcessor = GainAudioProcessor()
    val analysisProcessor = AnalysisAudioProcessor()

    /** The answer of `can_seek_to`. The listener sets it, so the call of the core never touches ExoPlayer. */
    @Volatile
    private var seekable = false

    // The fields below belong to the main thread.
    private var exo: ExoPlayer? = null
    private var currentToken = 0L
    private var holdPaused = false
    private var awaitingReady = false
    private var speed = 1f
    private var pitch = 1f
    private var pitchCorrection = true
    private var requestedVolume = 1f
    private var ducked = false
    private var lastStream: Triple<String, Int, Int>? = null

    /** The ReplayGain of each file that the player holds, by token (the current file and the next file). The core gives the value with the file. */
    private val gains = mutableMapOf<Long, Double>()
    private var pendingNextGainMessage: PlayerMessage? = null

    /** The gain that ExoPlayer applies now, in dB (ANDROID_ARCHITECTURE.md, section 6.4). The tests read it. */
    val appliedGainDb: Double get() = gainProcessor.gainDb

    /** The bytes of audio that went through the gain processor. The tests read it. */
    val gainProcessedBytes: Long get() = gainProcessor.processedBytes

    /** The ExoPlayer, for the session of milestone A6. Call it on the main thread only. */
    fun player(): ExoPlayer = exo ?: createPlayer().also { exo = it }

    override fun attach(events: PlayerEventSink) {
        sink = events
    }

    override fun load(request: LoadSpec) = post {
        if (request.url.isEmpty()) {
            stopPlayer()
            return@post
        }
        val player = player()
        currentToken = request.token.toLong()
        holdPaused = request.startPaused
        awaitingReady = true
        seekable = false
        lastStream = null
        sink?.streamInfo(codec = "", bitRate = 0, sampleRate = 0, channels = 0)
        sink?.state(EngineStateView.Loading)
        gains.clear()
        cancelNextGainMessage()
        gains[request.token.toLong()] = request.replaygainDb ?: 0.0
        request.next?.let { gains[it.token.toLong()] = it.replaygainDb ?: 0.0 }
        gainProcessor.gainDb = request.replaygainDb ?: 0.0
        if (request.isRadio) {
            radioUrls.add(request.url)
        }
        val items = listOfNotNull(
            item(request.token, request.url, request.cacheKey),
            request.next?.let { item(it.token, it.url, it.cacheKey) },
        )
        player.setMediaItems(items, 0, request.startPositionMs.toLong())
        request.next?.let { scheduleNextGainMessage(player, 1, it.replaygainDb ?: 0.0) }
        if (request.startPaused) {
            audioFocus?.onDeckStopped(this)
        } else {
            audioFocus?.onDeckPlaying(this)
        }
        player.playWhenReady = !request.startPaused
        player.prepare()
    }

    override fun setPaused(paused: Boolean) = post {
        holdPaused = paused
        if (paused) {
            audioFocus?.onDeckStopped(this)
        } else if (currentToken != 0L) {
            audioFocus?.onDeckPlaying(this)
        }
        exo?.playWhenReady = !paused
        sendPosition()
    }

    override fun seek(positionMs: ULong) = post {
        exo?.let {
            awaitingReady = true
            it.seekTo(positionMs.toLong())
        }
    }

    override fun setSpeed(speed: Double) = post {
        this.speed = speed.toFloat()
        applySpeed()
    }

    fun setPitch(pitch: Float) = post {
        this.pitch = pitch
        applySpeed()
    }

    override fun setPitchCorrection(enabled: Boolean) = post {
        pitchCorrection = enabled
        applySpeed()
    }

    override fun setVolume(volume: Float) = post {
        requestedVolume = volume.coerceIn(0f, 1f)
        applyVolume()
    }

    fun setDucked(ducked: Boolean) = post {
        this.ducked = ducked
        applyVolume()
    }

    private fun applyVolume() {
        exo?.volume = if (ducked) requestedVolume * DUCK_VOLUME else requestedVolume
    }

    override fun setGain(gainDb: Double) = post {
        // The core sets the gain of the file that plays. The file that follows keeps the gain that came with it.
        gains[currentToken] = gainDb
        gainProcessor.gainDb = gainDb
    }

    override fun setEqualizer(eq: EqSettingsView?) {
        eqProcessor.setSettings(eq)
    }

    override fun setNext(next: NextTrackSpec?) = post {
        val player = exo ?: return@post
        if (currentToken == 0L) return@post
        cancelNextGainMessage()
        gains.keys.retainAll { it == currentToken }
        next?.let { gains[it.token.toLong()] = it.replaygainDb ?: 0.0 }
        val index = player.currentMediaItemIndex + 1
        when {
            next == null && player.mediaItemCount > index -> player.removeMediaItems(index, player.mediaItemCount)
            next == null -> Unit
            player.mediaItemCount > index -> {
                player.replaceMediaItem(index, item(next.token, next.url, next.cacheKey))
                scheduleNextGainMessage(player, index, next.replaygainDb ?: 0.0)
            }
            else -> {
                player.addMediaItem(item(next.token, next.url, next.cacheKey))
                scheduleNextGainMessage(player, index, next.replaygainDb ?: 0.0)
            }
        }
    }

    override fun canSeekTo(positionMs: ULong): Boolean = seekable

    private fun post(work: () -> Unit) {
        handler.post(work)
    }

    /** [cacheKey] is empty for a stream that the cache shall not hold. The player then sets no custom key (see [AudioCache.wrap]). */
    private fun item(token: ULong, url: String, cacheKey: String): MediaItem = MediaItem.Builder()
        .setUri(mediaAddress(url))
        .setMediaId(token.toString())
        .setCustomCacheKey(cacheKey.ifEmpty { null })
        .build()

    private fun applySpeed(player: ExoPlayer? = exo) {
        player?.playbackParameters = computePlaybackParameters(speed, pitch, pitchCorrection)
    }

    private fun scheduleNextGainMessage(player: ExoPlayer, mediaItemIndex: Int, gainDb: Double) {
        pendingNextGainMessage = player.createMessage { _, payload ->
            (payload as? Double)?.let { gainProcessor.gainDb = it }
        }
            .setPosition(mediaItemIndex, 0L)
            .setPayload(gainDb)
            .setDeleteAfterDelivery(true)
            .send()
    }

    private fun cancelNextGainMessage() {
        pendingNextGainMessage?.cancel()
        pendingNextGainMessage = null
    }

    private fun stopPlayer() {
        currentToken = 0L
        seekable = false
        awaitingReady = false
        audioFocus?.onDeckStopped(this)
        cancelNextGainMessage()
        gains.clear()
        exo?.let {
            it.stop()
            it.clearMediaItems()
        }
        sink?.state(EngineStateView.Idle)
    }

    private fun createPlayer(): ExoPlayer {
        // A file from the downloads has no `http` scheme: `DefaultDataSource` reads it from the disk and never asks the cache.
        // The streams go to the audio cache and then to the OkHttp client. Only a stream with a key from the core is cached.
        // Radio streams use `radioCallFactory` directly so third-party plain-HTTP streams and redirects are not blocked.
        val cachedUpstream = audioCache.wrap(OkHttpDataSource.Factory(callFactory()))
        val radioUpstream = OkHttpDataSource.Factory(radioCallFactory())
        val upstream = DataSource.Factory {
            RoutingDataSource(
                standard = cachedUpstream.createDataSource(),
                radio = radioUpstream.createDataSource(),
                isRadio = { uri -> uri.toString() in radioUrls },
            )
        }
        val sources = DefaultMediaSourceFactory(context)
            .setDataSourceFactory(DefaultDataSource.Factory(context, upstream))
        val audio = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()
        val renderers = object : DefaultRenderersFactory(context) {
            override fun buildAudioSink(context: Context, enableFloatOutput: Boolean, enableAudioOutputPlaybackParams: Boolean): AudioSink =
                DefaultAudioSink.Builder(context)
                    .setEnableFloatOutput(enableFloatOutput)
                    .setEnableAudioOutputPlaybackParameters(enableAudioOutputPlaybackParams)
                    .setAudioProcessors(arrayOf(eqProcessor, gainProcessor, analysisProcessor))
                    .build()
        }
        val player = ExoPlayer.Builder(context, renderers)
            .setLooper(Looper.getMainLooper())
            .setMediaSourceFactory(sources)
            .setAudioAttributes(audio, /* handleAudioFocus = */ audioFocus == null)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        player.addListener(Listener())
        applySpeed(player)
        return player
    }

    private fun sendPosition() {
        val player = exo ?: return
        if (currentToken == 0L) return
        sink?.position(player.currentPosition * MICROSECONDS_PER_MILLISECOND, SystemClock.elapsedRealtimeNanos())
    }

    private val ticker = object : Runnable {
        override fun run() {
            sendPosition()
            if (exo?.isPlaying == true) handler.postDelayed(this, POSITION_INTERVAL_MS)
        }
    }

    private fun sendDuration() {
        val duration = exo?.duration ?: C.TIME_UNSET
        sink?.duration(if (duration == C.TIME_UNSET || duration <= 0L) null else duration)
    }

    private inner class Listener : Player.Listener {
        override fun onPlaybackStateChanged(playbackState: Int) {
            val player = exo ?: return
            when (playbackState) {
                Player.STATE_READY -> {
                    seekable = player.isCurrentMediaItemSeekable
                    sendDuration()
                    if (awaitingReady) {
                        awaitingReady = false
                        sendPosition()
                        sink?.state(EngineStateView.Ready)
                    }
                }
                Player.STATE_ENDED -> if (currentToken != 0L) {
                    audioFocus?.onDeckStopped(this@ExoAudioPlayer)
                    sendPosition()
                    sink?.state(EngineStateView.Ended)
                }
                else -> Unit
            }
        }

        override fun onPositionDiscontinuity(
            oldPosition: Player.PositionInfo,
            newPosition: Player.PositionInfo,
            reason: Int,
        ) {
            if (reason != Player.DISCONTINUITY_REASON_SEEK) return
            sendPosition()
            // A seek inside the buffer keeps the state READY, so no state callback follows.
            if (exo?.playbackState == Player.STATE_READY && awaitingReady) {
                awaitingReady = false
                sink?.state(EngineStateView.Ready)
            }
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            if (reason != Player.MEDIA_ITEM_TRANSITION_REASON_AUTO) return
            val token = mediaItem?.mediaId?.toLongOrNull() ?: return
            val player = exo ?: return
            cancelNextGainMessage()
            currentToken = token
            gains.keys.retainAll { it == token }
            gainProcessor.gainDb = gains[token] ?: 0.0
            seekable = player.isCurrentMediaItemSeekable
            // The core holds the pause state, as it does for a file that starts the first time.
            if (player.playWhenReady == holdPaused) player.playWhenReady = !holdPaused
            // Drop the file that ended. The next set_next call then finds the new file at index 0.
            handler.post {
                val index = exo?.currentMediaItemIndex ?: 0
                if (index > 0) exo?.removeMediaItems(0, index)
            }
            sink?.trackChanged(token.toULong())
            sendDuration()
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            handler.removeCallbacks(ticker)
            if (isPlaying) {
                ticker.run()
            } else {
                sendPosition()
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS ||
                reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_BECOMING_NOISY
            ) {
                holdPaused = !playWhenReady
                onEngineChoice(playWhenReady)
            }
        }

        override fun onTracksChanged(tracks: Tracks) {
            val format = tracks.groups
                .firstOrNull { it.type == C.TRACK_TYPE_AUDIO && it.isSelected }
                ?.getTrackFormat(0)
                ?: return
            val bitRate = (if (format.averageBitrate > 0) format.averageBitrate else format.bitrate).coerceAtLeast(0)
            val codec = (format.sampleMimeType ?: "").substringAfter('/').removePrefix("x-")
            val info = Triple(codec, bitRate, format.sampleRate.coerceAtLeast(0))
            if (info == lastStream) return
            lastStream = info
            sink?.streamInfo(codec, bitRate, info.third, format.channelCount.coerceAtLeast(0))
        }

        override fun onPlayerError(error: PlaybackException) {
            // The text holds no address: the cause can name the request.
            val cause = error.cause?.javaClass?.simpleName.orEmpty()
            sink?.state(EngineStateView.Error(reason = "${error.errorCodeName} $cause".trim()))
        }
    }

    private class RoutingDataSource(
        private val standard: DataSource,
        private val radio: DataSource,
        private val isRadio: (android.net.Uri) -> Boolean,
    ) : DataSource {
        private var active: DataSource? = null

        override fun addTransferListener(transferListener: TransferListener) {
            standard.addTransferListener(transferListener)
            radio.addTransferListener(transferListener)
        }

        override fun open(dataSpec: DataSpec): Long {
            val delegate = if (isRadio(dataSpec.uri)) radio else standard
            active = delegate
            return delegate.open(dataSpec)
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
            active?.read(buffer, offset, length) ?: C.RESULT_END_OF_INPUT

        override fun getUri(): android.net.Uri? = active?.uri

        override fun close() {
            val current = active ?: return
            active = null
            current.close()
        }
    }

    internal companion object {
        private const val POSITION_INTERVAL_MS = 250L
        private const val MICROSECONDS_PER_MILLISECOND = 1000L
        private const val DUCK_VOLUME = 0.2f
        private const val MIN_PLAYBACK_FACTOR = 0.25f
        private const val MAX_PLAYBACK_FACTOR = 4.0f

        internal fun computePlaybackParameters(
            speed: Float,
            pitch: Float,
            pitchCorrection: Boolean,
        ): PlaybackParameters {
            val effectiveSpeed = speed.coerceIn(MIN_PLAYBACK_FACTOR, MAX_PLAYBACK_FACTOR)
            val effectivePitch = ((if (pitchCorrection) 1f else speed) * pitch)
                .coerceIn(MIN_PLAYBACK_FACTOR, MAX_PLAYBACK_FACTOR)
            return PlaybackParameters(effectiveSpeed, effectivePitch)
        }
    }
}
