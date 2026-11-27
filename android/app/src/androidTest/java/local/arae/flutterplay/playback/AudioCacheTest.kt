// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.content.Context
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.MessageDigest
import java.util.UUID
import kotlin.math.PI
import kotlin.math.sin
import local.arae.flutterplay.core.LoadSpec
import local.arae.flutterplay.data.FakeServerSession
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The audio cache (OFFLINE_DESIGN.md, section 13.2, milestone O8). The tests of the player use an own `AudioCache` in a folder of their own,
 * and the addresses of the fake server with the key that the core would give. The last test uses the cache of the application and the core.
 * The fake server logs each "stream" request (`streamCalls`). It shall run with `--stream-seconds 30` and the argument `-e serverUrl`.
 */
@RunWith(AndroidJUnit4::class)
class AudioCacheTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private val folder = File(context.filesDir, "audio-cache-test-${UUID.randomUUID()}")
    private var limitMib = 512
    private lateinit var cache: AudioCache
    private lateinit var audio: ExoAudioPlayer

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        FakeServerSession.resetServer()
        folder.deleteRecursively()
        newPlayer()
    }

    @After
    fun tearDown() {
        if (::audio.isInitialized) onMain { audio.player().release() }
        folder.deleteRecursively()
        File(context.filesDir, "audio-cache-files").deleteRecursively()
    }

    /** A player with a cache of the limit in [limitMib]. A player of an earlier call is released first. The folder keeps the cache of the test. */
    private fun newPlayer() {
        cache = AudioCache(context, folder) { limitMib }
        audio = ExoAudioPlayer(context, { OkHttpClient() }, cache, onEngineChoice = {})
    }

    @Test
    fun theSecondPlayOfASongMakesNoRequestAndTheNewAddressDoesNotMatter() {
        playAndWaitForTheCache(1u, "s0-0-0", KEY_A, salt = "aaaa")
        assertEquals(1, FakeServerSession.streamCalls().size)
        assertEquals(setOf(KEY_A), cache.keys)
        // Another salt gives another address. The key is the same, so the cache serves the song.
        audio.load(spec(2u, streamAddress("s0-0-0", salt = "bbbb"), KEY_A))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        assertEquals("the second play asked the server", 1, FakeServerSession.streamCalls().size)
    }

    @Test
    fun aSeekInASongThatTheCacheHoldsMakesNoRequest() {
        playAndWaitForTheCache(1u, "s0-0-0", KEY_A, salt = "aaaa")
        audio.load(spec(2u, streamAddress("s0-0-0", salt = "bbbb"), KEY_A))
        waitUntil { onMain { audio.player().isPlaying } }
        audio.seek(20_000u)
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition in 20_000L..22_500L } }
        assertEquals(1, FakeServerSession.streamCalls().size)
        assertEquals(null, onMain { audio.player().playerError })
    }

    @Test
    fun twoKeysDoNotShareData() {
        playAndWaitForTheCache(1u, "s0-0-0", KEY_A, salt = "aaaa")
        playAndWaitForTheCache(2u, "s0-0-0", KEY_B, salt = "bbbb")
        assertEquals(2, FakeServerSession.streamCalls().size)
        assertEquals(setOf(KEY_A, KEY_B), cache.keys)
    }

    @Test
    fun theLimitEvictsTheSongThatWasNotUsedForTheLongestTime() {
        limitMib = 1
        newPlayer()
        val keys = listOf("s0-0-0", "s0-0-1", "s0-0-2", "s0-1-0", "s0-1-1").map { "p/$it/0-" }
        listOf("s0-0-0", "s0-0-1", "s0-0-2", "s0-1-0", "s0-1-1").forEachIndexed { index, song ->
            playAndWaitForTheCache((index + 1).toULong(), song, keys[index], salt = "aaaa")
        }
        // A stop ends the loads, so that the cache has all spans.
        audio.load(spec(99u, "", ""))
        waitUntil { cache.usedBytes <= ONE_MIB }
        assertTrue("the first song is still in the cache: ${cache.keys}", keys.first() !in cache.keys)
        assertTrue("the last song is gone: ${cache.keys}", keys.last() in cache.keys)
    }

    @Test
    fun aStreamWithoutAKeyIsNotCached() {
        audio.load(spec(1u, streamAddress("s0-0-0", salt = "aaaa"), ""))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        waitUntil { onMain { audio.player().let { it.duration > 0 && it.bufferedPosition >= it.duration } } }
        assertEquals(emptySet<String>(), cache.keys)
        assertEquals(0L, cache.usedBytes)
    }

    @Test
    fun aLocalFileNeverWritesToTheCacheEvenWithAKey() {
        val file = writeWave(File(folder.parentFile, "audio-cache-files").also { it.mkdirs() }.resolve("song.wav"))
        audio.load(spec(1u, file.path, KEY_A))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        assertEquals(emptySet<String>(), cache.keys)
        assertEquals(0L, cache.usedBytes)
    }

    @Test
    fun clearEmptiesTheCacheAndPlaybackStillWorks() {
        playAndWaitForTheCache(1u, "s0-0-0", KEY_A, salt = "aaaa")
        assertTrue(cache.usedBytes > 0)
        cache.clear()
        assertEquals(emptySet<String>(), cache.keys)
        assertEquals(0L, cache.usedBytes)
        audio.load(spec(2u, streamAddress("s0-0-0", salt = "bbbb"), KEY_A))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        assertEquals("a cleared cache asks the server again", 2, FakeServerSession.streamCalls().size)
    }

    @Test
    fun aCacheThatIsOffHoldsNothingAndTheSongPlays() {
        limitMib = 0
        newPlayer()
        playAndWaitForTheCache(1u, "s0-0-0", KEY_A, salt = "aaaa")
        assertEquals(emptySet<String>(), cache.keys)
        assertEquals(0L, cache.usedBytes)
        assertFalse(folder.exists() && folder.list().orEmpty().isNotEmpty())
    }

    @Test
    fun theCoreGivesTheKeyAndTheSecondPlayOfASongUsesTheCache() {
        val app = FakeServerSession.app
        FakeServerSession.signInAndSync()
        try {
            app.audioCache.clear()
            FakeServerSession.control("""{"clearStreamCalls":true}""")
            app.core.library.playSongs(listOf("s0-0-0"), 0u)
            waitUntil { (app.core.player.value?.positionMs ?: 0L) > POSITION_MS }
            waitUntil { onMain { app.audio.player().let { it.duration > 0 && it.bufferedPosition >= it.duration } } }
            // The song that plays is stored under the key of the core: the profile, the song, the limit, and the format.
            val key = app.audioCache.keys.single()
            assertTrue(key, key.endsWith("/s0-0-0/0-"))
            assertFalse("a login token is in the key: $key", key.contains("t="))
            assertEquals(1, FakeServerSession.streamCalls().size)
            // Play it again. The core builds a new address with a new salt, and the cache serves the song.
            app.core.library.playSongs(listOf("s0-0-1"), 0u)
            waitUntil { playingSong() == "s0-0-1" && FakeServerSession.streamCalls().size == 2 }
            app.core.library.playSongs(listOf("s0-0-0"), 0u)
            waitUntil { playingSong() == "s0-0-0" && (app.core.player.value?.positionMs ?: 0L) > POSITION_MS }
            assertEquals(listOf("s0-0-0", "s0-0-1"), FakeServerSession.streamCalls().map { it.songId })
        } finally {
            app.core.library.queueClear()
            FakeServerSession.forget()
        }
    }

    /** Load a stream, wait until it plays, and wait until the cache holds all of it. */
    private fun playAndWaitForTheCache(token: ULong, songId: String, key: String, salt: String) {
        audio.load(spec(token, streamAddress(songId, salt), key))
        waitUntil { onMain { audio.player().isPlaying && audio.player().currentPosition > POSITION_MS } }
        waitUntil { onMain { audio.player().let { it.duration > 0 && it.bufferedPosition >= it.duration } } }
    }

    /** The id of the song that the core plays now. */
    private fun playingSong(): String? {
        val core = FakeServerSession.core
        return core.queue.value.firstOrNull { it.entryId == core.player.value?.currentEntryId }?.song?.id
    }

    /** A wave file with a tone: 8000 samples each second, 16 bit, one channel, 3 seconds. */
    private fun writeWave(file: File): File {
        val samples = SAMPLE_RATE * 3
        val data = ByteBuffer.allocate(samples * 2).order(ByteOrder.LITTLE_ENDIAN)
        repeat(samples) { data.putShort((sin(2 * PI * TONE_HZ * it / SAMPLE_RATE) * AMPLITUDE).toInt().toShort()) }
        val header = ByteBuffer.allocate(WAVE_HEADER).order(ByteOrder.LITTLE_ENDIAN)
        header.put("RIFF".toByteArray()).putInt(WAVE_HEADER - 8 + data.capacity()).put("WAVE".toByteArray())
        header.put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(1).putInt(SAMPLE_RATE).putInt(SAMPLE_RATE * 2).putShort(2).putShort(16)
        header.put("data".toByteArray()).putInt(data.capacity())
        file.writeBytes(header.array() + data.array())
        return file
    }

    private fun spec(token: ULong, url: String, cacheKey: String) = LoadSpec(
        token = token,
        url = url,
        startPaused = false,
        startPositionMs = 0u,
        replaygainDb = null,
        next = null,
        cacheKey = cacheKey,
    )

    /** A stream of the fake server with the login of its default account. A new [salt] gives a new address, as each request of the core does. */
    private fun streamAddress(songId: String, salt: String): String {
        val token = MessageDigest.getInstance("MD5").digest("correct horse$salt".toByteArray()).joinToString("") { "%02x".format(it) }
        return "${FakeServerSession.serverUrl}/rest/stream?id=$songId&u=ann&t=$token&s=$salt&v=1.16.1&c=flutterplay-test"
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
        const val KEY_A = "p/s0-0-0/a"
        const val KEY_B = "p/s0-0-0/b"
        const val ONE_MIB = 1024L * 1024L
        const val POSITION_MS = 600L
        const val WAVE_HEADER = 44
        const val WAIT_MS = 20_000L
        const val POLL_MS = 100L
        const val SAMPLE_RATE = 8_000
        const val TONE_HZ = 440
        const val AMPLITUDE = 3_000
    }
}
