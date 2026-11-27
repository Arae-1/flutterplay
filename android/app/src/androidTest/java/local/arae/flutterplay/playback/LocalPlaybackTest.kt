// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.content.Context
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.MessageDigest
import kotlin.math.PI
import kotlin.math.sin
import local.arae.flutterplay.core.LoadSpec
import local.arae.flutterplay.core.NextTrackSpec
import local.arae.flutterplay.data.FakeServerSession
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The player plays the files of the downloads (OFFLINE_DESIGN.md, section 13.1). The core gives the path of a file to the player as a
 * path that starts with "/". The tests give the same paths to `ExoAudioPlayer` and read the state of ExoPlayer.
 * The tests of the streams need the fake server of the playback tests (`--stream-seconds 30`) and the argument `-e serverUrl`.
 * The other tests need no server.
 */
@RunWith(AndroidJUnit4::class)
class LocalPlaybackTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private val folder = File(context.filesDir, "local-playback-test")
    private val audio = ExoAudioPlayer(context, { OkHttpClient() }, AudioCache(context) { 0 }, onEngineChoice = {})
    private val events = Recorder()

    private class Recorder : Player.Listener {
        data class Transition(val mediaId: String?, val reason: Int)

        val transitions = mutableListOf<Transition>()
        val errors = mutableListOf<PlaybackException>()

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            synchronized(this) { transitions += Transition(mediaItem?.mediaId, reason) }
        }

        override fun onPlayerError(error: PlaybackException) {
            synchronized(this) { errors += error }
        }

        fun automaticTransitionTo(mediaId: String): Boolean = synchronized(this) {
            transitions.any { it.mediaId == mediaId && it.reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO }
        }

        fun errorCodes(): List<Int> = synchronized(this) { errors.map { it.errorCode } }
    }

    @Before
    fun setUp() {
        folder.deleteRecursively()
        check(folder.mkdirs())
        onMain { audio.player().addListener(events) }
    }

    @After
    fun tearDown() {
        onMain { audio.player().release() }
        folder.deleteRecursively()
    }

    @Test
    fun aFileThatIsGivenAsAPathPlays() {
        val file = writeWave("song.wav", seconds = 3)
        audio.load(spec(1u, file.path))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        val duration = onMain { audio.player().duration }
        assertTrue("duration $duration", duration in 2_900L..3_100L)
    }

    @Test
    fun aNameWithTheCharactersOfAnAddressPlays() {
        val file = writeWave("a b#c?d%e é.wav", seconds = 3)
        audio.load(spec(1u, file.path))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        assertEquals(emptyList<Int>(), events.errorCodes())
    }

    @Test
    fun aSeekInAFileLandsOnTheTarget() {
        val file = writeWave("song.wav", seconds = 6)
        audio.load(spec(1u, file.path))
        waitUntil { onMain { audio.player().isPlaying } }
        audio.seek(4_000u)
        waitUntil { onMain { audio.player().currentPosition in 4_000L..5_500L && audio.player().isPlaying } }
        assertTrue(audio.canSeekTo(4_000u))
    }

    @Test
    fun aFileFollowsAFileWithoutANewLoad() {
        val first = writeWave("one.wav", seconds = 2)
        val second = writeWave("two.wav", seconds = 3)
        audio.load(spec(1u, first.path, next = NextTrackSpec(2u, second.path, null, "")))
        waitUntil { events.automaticTransitionTo("2") }
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentMediaItem?.mediaId == "2" && audio.player().currentPosition > POSITION_MS } }
        assertEquals(emptyList<Int>(), events.errorCodes())
    }

    @Test
    fun aFileFollowsAStream() {
        assumeNotNull(FakeServerSession.serverUrl)
        val stream = streamAddress("s0-0-0")
        audio.load(spec(1u, stream, next = NextTrackSpec(2u, writeWave("two.wav", seconds = 3).path, null, "")))
        waitUntil { onMain { audio.player().isPlaying && audio.player().duration > 0 } }
        // Move to the end of the stream, so that the file starts after about a second.
        onMain { audio.player().seekTo(audio.player().duration - END_GAP_MS) }
        waitUntil { events.automaticTransitionTo("2") }
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        assertEquals(emptyList<Int>(), events.errorCodes())
    }

    @Test
    fun aStreamFollowsAFile() {
        assumeNotNull(FakeServerSession.serverUrl)
        val file = writeWave("one.wav", seconds = 2)
        audio.load(spec(1u, file.path, next = NextTrackSpec(2u, streamAddress("s0-0-0"), null, "")))
        waitUntil { events.automaticTransitionTo("2") }
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentMediaItem?.mediaId == "2" && audio.player().currentPosition > POSITION_MS } }
        assertEquals(emptyList<Int>(), events.errorCodes())
    }

    @Test
    fun aMissingFileGivesAnErrorAndTheNextLoadPlays() {
        audio.load(spec(1u, File(folder, "gone.wav").path))
        waitUntil { events.errorCodes().isNotEmpty() }
        assertEquals(listOf(PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND), events.errorCodes())
        audio.load(spec(2u, writeWave("song.wav", seconds = 3).path))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
    }

    private fun spec(token: ULong, url: String, next: NextTrackSpec? = null) = LoadSpec(
        token = token,
        url = url,
        startPaused = false,
        startPositionMs = 0u,
        replaygainDb = null,
        next = next,
        cacheKey = "",
    )

    /** A stream of the fake server, with the login of its default account. The token is the same kind as the token of the core. */
    private fun streamAddress(songId: String): String {
        val salt = "0123456789abcdef"
        val token = MessageDigest.getInstance("MD5").digest("correct horse$salt".toByteArray()).joinToString("") { "%02x".format(it) }
        return "${FakeServerSession.serverUrl}/rest/stream?id=$songId&u=ann&t=$token&s=$salt&v=1.16.1&c=flutterplay-test"
    }

    /** A wave file with a quiet tone: 8000 samples each second, 16 bit, one channel. */
    private fun writeWave(name: String, seconds: Int): File {
        val samples = SAMPLE_RATE * seconds
        val data = ByteBuffer.allocate(samples * 2).order(ByteOrder.LITTLE_ENDIAN)
        repeat(samples) { data.putShort((sin(2 * PI * TONE_HZ * it / SAMPLE_RATE) * AMPLITUDE).toInt().toShort()) }
        val header = ByteBuffer.allocate(WAVE_HEADER_BYTES).order(ByteOrder.LITTLE_ENDIAN)
        header.put("RIFF".toByteArray()).putInt(WAVE_HEADER_BYTES - 8 + data.capacity()).put("WAVE".toByteArray())
        header.put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(SAMPLE_RATE).putInt(SAMPLE_RATE * 2).putShort(2).putShort(16)
        header.put("data".toByteArray()).putInt(data.capacity())
        val bytes = ByteArrayOutputStream().apply { write(header.array()); write(data.array()) }.toByteArray()
        return File(folder, name).also { it.writeBytes(bytes) }
    }

    private fun waitUntil(timeoutMs: Long = WAIT_MS, condition: () -> Boolean) {
        val end = System.currentTimeMillis() + timeoutMs
        while (!condition()) {
            check(System.currentTimeMillis() < end) { "The condition did not become true in $timeoutMs ms." }
            Thread.sleep(POLL_MS)
        }
    }

    private fun <T> onMain(block: () -> T): T {
        var result: Result<T>? = null
        instrumentation.runOnMainSync { result = runCatching(block) }
        return result!!.getOrThrow()
    }

    private companion object {
        const val SAMPLE_RATE = 8_000
        const val TONE_HZ = 440
        const val AMPLITUDE = 3_000
        const val WAVE_HEADER_BYTES = 44
        const val POSITION_MS = 400L
        const val END_GAP_MS = 1_000L
        const val WAIT_MS = 15_000L
        const val POLL_MS = 100L
    }
}
