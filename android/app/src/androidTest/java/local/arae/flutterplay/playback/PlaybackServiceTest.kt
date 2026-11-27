// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import android.app.Notification
import android.app.NotificationManager
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.FlutterplayApplication
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.data.FakeServerSession
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The playback service and the media session against `flutterplay-fakeserver` (MOBILE_TESTING.md, "Playback service tests").
 * The server shall run with `--stream-seconds 300`. Pass the address with `-e serverUrl http://127.0.0.1:<port>`.
 * The tests are skipped without it.
 *
 */
@RunWith(AndroidJUnit4::class)
class PlaybackServiceTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext
    private val app = context.applicationContext as FlutterplayApplication
    private val core get() = FakeServerSession.core
    private var scenario: ActivityScenario<MainActivity>? = null

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        // The test of the denied permission needs the permission to be off: `adb shell pm revoke` before the run (it kills the app).
        if (!notificationsDenied) {
            instrumentation.uiAutomation.grantRuntimePermission(context.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            core.library.queueClear()
            FakeServerSession.forget()
        }
    }

    private val notificationsDenied get() = InstrumentationRegistry.getArguments().getString("notifications") == "denied"

    private fun playThreeSongs() {
        val ids = runBlocking { core.library.songs(ListFilter(), 0, 3).rows.map { it.id } }
        core.library.playSongs(ids, 0u)
        waitUntil { core.player.value?.playing == true && (core.player.value?.positionMs ?: 0L) > POSITION_MS }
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

    private fun serviceRuns() = onMain { app.playbackSessionToken } != null

    private fun notifications(): List<Notification> =
        context.getSystemService(NotificationManager::class.java).activeNotifications.map { it.notification }

    private fun title(notification: Notification) = notification.extras.getCharSequence(Notification.EXTRA_TITLE)?.toString()

    private fun mediaNotification(): Notification? {
        val song = core.queue.value.firstOrNull { it.entryId == core.player.value?.currentEntryId }?.song ?: return null
        return notifications().firstOrNull { title(it) == song.title }
    }

    @Test
    fun theServiceStartsOnPlayAndTheNotificationShowsTheSongAndStop() {
        playThreeSongs()
        waitUntil { serviceRuns() && mediaNotification() != null }
        val notification = checkNotNull(mediaNotification())
        val song = core.queue.value.first { it.entryId == core.player.value?.currentEntryId }.song
        assertEquals(song.title, title(notification))
        assertTrue(notification.actions.orEmpty().any { it.title == "Stop" })
    }

    /** Run with `-e notifications denied` after `adb shell pm revoke local.arae.flutterplay android.permission.POST_NOTIFICATIONS`. */
    @Test
    fun thePlaybackAndTheServiceWorkWithTheNotificationPermissionDenied() {
        assumeTrue(notificationsDenied)
        assertEquals(
            android.content.pm.PackageManager.PERMISSION_DENIED,
            context.checkSelfPermission("android.permission.POST_NOTIFICATIONS"),
        )
        playThreeSongs()
        waitUntil { serviceRuns() }
        val before = core.player.value?.positionMs ?: 0L
        Thread.sleep(MOVE_MS)
        assertTrue(core.player.value?.playing == true && (core.player.value?.positionMs ?: 0L) > before)
        // The media notification does not need the permission. The system shows the media controls from the session.
        val token = checkNotNull(onMain { app.playbackSessionToken })
        val controller = android.media.session.MediaController(context, token)
        assertEquals(android.media.session.PlaybackState.STATE_PLAYING, controller.playbackState?.state)
    }

    @Test
    fun theStopButtonPausesClearsTheQueueAndStopsTheService() {
        playThreeSongs()
        waitUntil { serviceRuns() && mediaNotification() != null }
        val stop = checkNotNull(checkNotNull(mediaNotification()).actions.first { it.title == "Stop" })
        stop.actionIntent.send()
        waitUntil { core.queue.value.isEmpty() }
        waitUntil { core.player.value?.playing != true }
        waitUntil { !serviceRuns() }
        waitUntil { notifications().none { notification -> notification.actions.orEmpty().any { it.title == "Stop" } } }
        // The next playback starts the service again.
        playThreeSongs()
        waitUntil { serviceRuns() && mediaNotification() != null }
    }

    @Test
    fun theNextAndPreviousButtonsOfTheNotificationReachTheCore() {
        playThreeSongs()
        waitUntil { serviceRuns() && mediaNotification() != null }
        val next = checkNotNull(mediaNotification()).actions.first { it.title.toString().contains("Next", ignoreCase = true) }
        next.actionIntent.send()
        waitUntil { core.player.value?.queueIndex == 1u }
        val previous = checkNotNull(mediaNotification()).actions.first { it.title.toString().contains("Previous", ignoreCase = true) }
        previous.actionIntent.send()
        waitUntil { core.player.value?.queueIndex == 0u }
    }

    @Test
    fun theLossOfAudioFocusPausesThePlayback() {
        playThreeSongs()
        val audio = context.getSystemService(AudioManager::class.java)
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
            .setOnAudioFocusChangeListener {}
            .build()
        try {
            assertEquals(AudioManager.AUDIOFOCUS_REQUEST_GRANTED, audio.requestAudioFocus(request))
            waitUntil { core.player.value?.playing == false }
        } finally {
            audio.abandonAudioFocusRequest(request)
        }
    }

    @Test
    fun theSessionMetadataHasTheCoverIdAndNoAddressOfTheServer() {
        playThreeSongs()
        waitUntil { serviceRuns() && mediaNotification() != null }
        val token = checkNotNull(onMain { app.playbackSessionToken })
        val controller = android.media.session.MediaController(context, token)
        waitUntil { controller.metadata != null }
        val metadata = checkNotNull(controller.metadata)
        val song = core.queue.value.first { it.entryId == core.player.value?.currentEntryId }.song
        assertEquals(song.title, metadata.getString(android.media.MediaMetadata.METADATA_KEY_TITLE))
        val values = metadata.keySet().mapNotNull { metadata.getString(it) }
        assertTrue("The metadata has an address of the server: $values", values.none { it.startsWith("http") || it.contains("t=") })
        assertTrue(values.any { it.startsWith("flutterplay-cover:") })
    }

    /**
     * Plays a song and then follows the script `tools/mobile/check-playback-background.sh`. The script swipes the task away and
     * turns the screen off from outside. Each phase starts when the script creates the file with the name of the phase
     * in the folder of the app. The test then checks that the song still plays and that the service still runs,
     * and it writes `<phase>.ok`.
     */
    @Test
    fun theSongPlaysAfterTheSwipeAndWithTheScreenOff() {
        assumeNotNull(InstrumentationRegistry.getArguments().getString("scripted"))
        val folder = checkNotNull(context.getExternalFilesDir(null))
        listOf("swiped", "screen-off").forEach { folder.resolve(it).delete(); folder.resolve("$it.ok").delete() }
        playThreeSongs()
        waitUntil { serviceRuns() && mediaNotification() != null }
        folder.resolve("ready").writeText("")
        for (phase in listOf("swiped", "screen-off")) {
            waitUntil(SCRIPT_WAIT_MS) { folder.resolve(phase).exists() }
            val before = core.player.value?.positionMs ?: 0L
            Thread.sleep(MOVE_MS)
            assertTrue("The song does not play after the phase $phase.", core.player.value?.playing == true)
            assertTrue("The position does not move after the phase $phase.", (core.player.value?.positionMs ?: 0L) > before)
            assertTrue("The service does not run after the phase $phase.", serviceRuns())
            folder.resolve("$phase.ok").writeText("")
        }
    }

    private companion object {
        const val WAIT_MS = 60_000L
        const val SCRIPT_WAIT_MS = 300_000L
        const val MOVE_MS = 3_000L
        const val POLL_MS = 200L
        const val POSITION_MS = 1_500L
    }
}
