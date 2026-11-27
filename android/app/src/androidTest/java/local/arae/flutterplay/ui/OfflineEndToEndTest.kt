// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.content.Context
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import coil3.SingletonImageLoader
import coil3.decode.DataSource
import coil3.request.CachePolicy
import coil3.request.ErrorResult
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import java.io.File
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.R
import local.arae.flutterplay.core.AlbumListKind
import local.arae.flutterplay.core.AlbumRow
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.MarkKind
import local.arae.flutterplay.core.OfflineKindView
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.common.CoverData
import local.arae.flutterplay.ui.common.OfflineBarTags
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The offline feature from end to end (OFFLINE_DESIGN.md, milestone O9): a pinned album, a server that goes away, the automatic offline mode,
 * the lists and the covers from the device, the writes that wait, a network that returns (a real change of the default network of the emulator:
 * airplane mode on and off), and the writes that go out with the time of their start.
 *
 * The server shall have short songs, so that a scrobble counts after a few seconds. Start it with
 * `--artists 100 --albums 10 --songs 3 --stream-seconds 32 --song-seconds 32` (MOBILE_TESTING.md). The control path field `unreachableMs` stops it for a time.
 * The emulator reaches the fake server by `adb reverse`, which a change of the network does not cut, so the loss of the server is made by the server itself.
 */
@RunWith(AndroidJUnit4::class)
class OfflineEndToEndTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context get() = instrumentation.targetContext
    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val app get() = FakeServerSession.app
    private val report = StringBuilder()

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        instrumentation.uiAutomation.grantRuntimePermission(context.packageName, "android.permission.POST_NOTIFICATIONS")
        FakeServerSession.signInAndSync()
        // The tests choose the network rule: the downloads use any network.
        app.networkMeter.forceMetered(false)
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitForText("Albums")
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            shell("cmd connectivity airplane-mode disable")
            app.setWorkOffline(false)
            core.library.queueClear()
            app.networkMeter.forceMetered(null)
            FakeServerSession.forget()
            // The report holds the times of the last run. It is for the documentation, not for the check.
            context.getExternalFilesDir(null)?.let { File(it, "offline-e2e-report.txt").writeText(report.toString()) }
        }
    }

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) = compose.waitUntil(WAIT_MS) { shown(text) }

    private fun click(text: String) {
        waitForText(text)
        compose.onAllNodesWithText(text)[0].performClick()
    }

    private fun waitUntil(timeoutMs: Long = WAIT_MS, condition: () -> Boolean) = compose.waitUntil(timeoutMs, condition)

    private fun note(text: String) {
        report.appendLine(text)
    }

    /** A shell command as the shell user. The call returns when the command ends. */
    private fun shell(command: String): String =
        instrumentation.uiAutomation.executeShellCommand(command).use { descriptor ->
            java.io.FileInputStream(descriptor.fileDescriptor).bufferedReader().readText()
        }

    /** True when the fake server answers its control path. */
    private fun serverReachable(): Boolean = runCatching {
        OkHttpClient().newCall(Request.Builder().url("${FakeServerSession.serverUrl}/__control/state").build()).execute().use { it.isSuccessful }
    }.getOrDefault(false)

    private fun albums(count: Int): List<AlbumRow> = runBlocking { core.library.albums(ListFilter(), 0, count).rows }

    private fun pinAndWait(album: AlbumRow) {
        core.library.pin(PinKindView.ALBUM, album.id)
        waitUntil { core.pins.value.singleOrNull()?.let { it.songCount > 0 && it.playableCount == it.songCount } == true }
        // The cover of the pin comes with its songs.
        // The core call suspends, so the wait is a plain loop and not a condition of the Compose rule (which runs it while the main thread is held).
        val end = System.currentTimeMillis() + WAIT_MS
        while (runBlocking { core.library.coverOfflineFile(album.coverArtId) } == null) {
            check(System.currentTimeMillis() < end) { "The cover of the pin did not come." }
            Thread.sleep(POLL_MS)
        }
    }

    /** Load a cover as the screens do, with no memory cache, and return the result. */
    private fun loadCover(coverArtId: String, sizePx: Int) = runBlocking {
        val request = ImageRequest.Builder(context)
            .data(CoverData(coverArtId, sizePx) { core.library.coverUrl(coverArtId, sizePx) })
            .memoryCachePolicy(CachePolicy.DISABLED)
            .diskCacheKey("test|$coverArtId|$sizePx")
            .build()
        SingletonImageLoader.get(context).execute(request)
    }

    private fun clearCoverCaches() {
        app.coverCache.clear()
        SingletonImageLoader.get(context).memoryCache?.clear()
    }

    @Test
    fun aLostServerGoesOfflineAndAReturnedNetworkGoesOnlineAndSendsTheWrites() {
        val (pinned, other) = albums(2)
        pinAndWait(pinned)
        val songId = runBlocking { core.library.songs(ListFilter(albumId = pinned.id), 0, 3).rows }.first().id
        val returnedEvents = AtomicInteger()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        scope.launch { app.networkMeter.returned.collect { returnedEvents.incrementAndGet() } }
        try {
            // 1. The server goes away for a while. Three requests that fail to connect make the core switch to the automatic mode.
            FakeServerSession.control("""{"unreachableMs": $UNREACHABLE_MS}""")
            val lostAt = System.nanoTime()
            waitUntil { !serverReachable() }
            repeat(3) { runCatching { runBlocking { core.library.refreshHomeAlbums(AlbumListKind.NEWEST, true) } } }
            waitUntil { core.offline.value.kind == OfflineKindView.AUTOMATIC }
            note("automatic offline ${secondsSince(lostAt)} s after the loss of the server (3 requests that failed)")
            waitForText("The server cannot be reached.")

            // 2. The lists show the pinned album only.
            click("Albums")
            waitForText(pinned.name)
            assertFalse(shown(other.name))
            compose.onAllNodesWithContentDescription("Back")[0].performClick()

            // 3. The cover of the pin loads from its file. Another cover shows the placeholder: no network, no message.
            clearCoverCaches()
            val fromFile = loadCover(pinned.coverArtId, COVER_PX)
            assertTrue("the pinned cover: $fromFile", fromFile is SuccessResult && fromFile.dataSource == DataSource.DISK)
            val missing = loadCover(other.coverArtId, COVER_PX)
            assertTrue("a cover that the app never saw: $missing", missing is ErrorResult)

            // 4. A favourite and a play wait for the server. The scrobble keeps the time of the start of the song.
            core.library.setFavourite(MarkKind.SONG, songId, true)
            val playStartedMs = System.currentTimeMillis()
            core.library.playSongs(listOf(songId), 0u)
            waitUntil { (core.session.value?.pendingWrites ?: 0) >= 2 }
            // The song is 32 seconds long, so its scrobble counts after 16 seconds of play. The count grows with it.
            val afterThreshold = playStartedMs + SCROBBLE_AFTER_MS
            while (System.currentTimeMillis() < afterThreshold) Thread.sleep(POLL_MS)
            val countBeforeScrobble = core.session.value!!.pendingWrites
            waitUntil { (core.session.value?.pendingWrites ?: 0) > countBeforeScrobble || System.currentTimeMillis() > afterThreshold + SETTLE_MS }
            val waiting = core.session.value!!.pendingWrites
            val barText = context.resources.getQuantityString(R.plurals.offline_bar_writes, waiting, waiting)
            waitUntil { compose.onAllNodes(androidx.compose.ui.test.hasText(barText, substring = true)).fetchSemanticsNodes().isNotEmpty() }
            note("writes that wait: $waiting (\"$barText\"), ${secondsSince(lostAt)} s after the loss")
            assertEquals(OfflineKindView.AUTOMATIC, core.offline.value.kind)

            // 5. The server is back. The network of the emulator goes away and comes back: a real change of the default network.
            waitUntil(UNREACHABLE_MS.toLong()) { serverReachable() }
            val backAt = System.nanoTime()
            val before = returnedEvents.get()
            shell("cmd connectivity airplane-mode enable")
            Thread.sleep(AIRPLANE_MS)
            shell("cmd connectivity airplane-mode disable")
            waitUntil { returnedEvents.get() > before }
            note("the network returned ${secondsSince(backAt)} s after the server")
            waitUntil(ONLINE_MS) { core.offline.value.kind == OfflineKindView.ONLINE }
            val onlineAfter = secondsSince(backAt)
            note("online ${onlineAfter} s after the server was back")
            assertTrue("the probe timer, not the network, may have ended the mode: $onlineAfter s", onlineAfter < PROBE_TIMER_FLOOR_S)
            waitUntil { core.session.value?.pendingWrites == 0 }

            // 6. The writes arrived. The scrobble has the time of the start of the song, not the time of the sending.
            val scrobble = FakeServerSession.serverScrobbles().single { it.songId == songId && it.submission }
            assertTrue("the time of the scrobble ${scrobble.playedAtMs} and the start $playStartedMs", scrobble.playedAtMs in (playStartedMs - SKEW_MS)..(playStartedMs + SKEW_MS))
            assertTrue(FakeServerSession.annotationCalls().any { it.contains(songId) })
            compose.waitUntil(WAIT_MS) { compose.onAllNodes(hasTestTag(OfflineBarTags.Bar)).fetchSemanticsNodes().isEmpty() }
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun aManualOfflineModeStaysThroughARealChangeOfTheNetwork() {
        app.setWorkOffline(true)
        waitUntil { core.offline.value.kind == OfflineKindView.MANUAL }
        val returnedEvents = AtomicInteger()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        scope.launch { app.networkMeter.returned.collect { returnedEvents.incrementAndGet() } }
        try {
            shell("cmd connectivity airplane-mode enable")
            Thread.sleep(AIRPLANE_MS)
            shell("cmd connectivity airplane-mode disable")
            waitUntil { returnedEvents.get() > 0 }
            Thread.sleep(SETTLE_MS)
            assertEquals(OfflineKindView.MANUAL, core.offline.value.kind)
            waitForText("Offline mode is on.")
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun theCoversComeFromTheFilesOfAPinWhenTheSizeFitsOrTheAppIsOffline() {
        val (pinned, other) = albums(2)
        pinAndWait(pinned)
        // Online, a size up to 512 pixels comes from the file. A larger size comes from the server, which is sharper.
        clearCoverCaches()
        val small = loadCover(pinned.coverArtId, COVER_PX)
        assertTrue("small: $small", small is SuccessResult && small.dataSource == DataSource.DISK)
        clearCoverCaches()
        val large = loadCover(pinned.coverArtId, LARGE_COVER_PX)
        assertTrue("large: $large", large is SuccessResult && large.dataSource == DataSource.NETWORK)
        // Offline, the file serves every size, and a cover without a file or a cache entry shows the placeholder with no request.
        app.setWorkOffline(true)
        waitUntil { core.offline.value.kind == OfflineKindView.MANUAL }
        clearCoverCaches()
        val offlineLarge = loadCover(pinned.coverArtId, LARGE_COVER_PX)
        assertTrue("offline, large: $offlineLarge", offlineLarge is SuccessResult && offlineLarge.dataSource == DataSource.DISK)
        val missing = loadCover(other.coverArtId, COVER_PX)
        assertTrue("offline, no file: $missing", missing is ErrorResult)
        // A cover that the app saw while it was online stays in the cache of the covers.
        app.setWorkOffline(false)
        waitUntil { core.offline.value.kind == OfflineKindView.ONLINE }
        val seen = loadCover(other.coverArtId, COVER_PX)
        assertTrue("online: $seen", seen is SuccessResult)
        app.setWorkOffline(true)
        waitUntil { core.offline.value.kind == OfflineKindView.MANUAL }
        SingletonImageLoader.get(context).memoryCache?.clear()
        val again = loadCover(other.coverArtId, COVER_PX)
        assertTrue("offline, seen online: $again", again is SuccessResult)
    }

    private fun secondsSince(startNanos: Long): Long = (System.nanoTime() - startNanos) / NANOS_PER_SECOND

    private companion object {
        const val UNREACHABLE_MS = 50_000
        const val AIRPLANE_MS = 2_500L
        const val SETTLE_MS = 2_000L
        const val SCROBBLE_AFTER_MS = 18_000L
        const val COVER_PX = 256
        const val LARGE_COVER_PX = 1024
        const val SKEW_MS = 5_000L
        const val ONLINE_MS = 25_000L
        const val PROBE_TIMER_FLOOR_S = 14L
        const val NANOS_PER_SECOND = 1_000_000_000L
        const val WAIT_MS = 120_000L
        const val POLL_MS = 200L
    }
}
