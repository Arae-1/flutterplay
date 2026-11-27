// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.app.NotificationManager
import android.service.notification.StatusBarNotification
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.core.ListFilter
import local.arae.flutterplay.core.PinKindView
import local.arae.flutterplay.core.StopReasonView
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.offline.OfflineJobService
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The download job and its notification (OFFLINE_DESIGN.md, milestone O7). The fake server serves the files of the songs slowly
 * (`fileBytesPerSecond`), so the job runs long enough to be stopped. The test uses the shell of the system for the commands of
 * `cmd jobscheduler` (the page "User-initiated data transfer jobs" of the Android documentation names `run -f` and `timeout`).
 *
 * The tests of a stop of the process need a second process. `tools/mobile/check-offline-job.sh` runs them in phases (`-e phase`).
 * Without the argument `phase`, the tests of the job run in one process. Each test needs the permission `POST_NOTIFICATIONS`,
 * except the test of the denied permission (`-e phase denied`, the script revokes the permission first).
 */
@RunWith(AndroidJUnit4::class)
class OfflineJobTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val automation = instrumentation.uiAutomation
    private val context = instrumentation.targetContext
    private val phase get() = InstrumentationRegistry.getArguments().getString("phase")
    private val core get() = FakeServerSession.core
    private val app get() = FakeServerSession.app
    private val notifications get() = context.getSystemService(NotificationManager::class.java)
    private var scenario: ActivityScenario<MainActivity>? = null
    private val report = StringBuilder()

    @get:org.junit.Rule
    val testName = org.junit.rules.TestName()

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        // The phases that stop the process keep the state of the first process.
        if (phase != "kill-2") {
            FakeServerSession.signInAndSync()
        } else {
            runBlocking { waitFor("the saved profile") { core.pins.value.isNotEmpty() } }
        }
        FakeServerSession.control("""{"serveSongFiles":true,"songFileBytes":$FILE_BYTES,"fileBytesPerSecond":$FILE_RATE}""")
        app.networkMeter.forceMetered(false)
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null && phase != "kill-1") {
            shell("cmd jobscheduler cancel ${context.packageName} ${OfflineJobService.JOB_ID}")
            app.networkMeter.forceMetered(null)
            runBlocking { app.settings.update { it.copy(downloadWifiOnly = true) }.join() }
            FakeServerSession.forget()
        }
        File(context.getExternalFilesDir(null), "offline-job-${phase ?: "all"}.txt").appendText("== ${testName.methodName}\n$report")
    }

    // ---- helpers

    private fun note(text: String) {
        report.appendLine(text)
    }

    private fun shell(command: String): String =
        automation.executeShellCommand(command).use { descriptor -> java.io.FileInputStream(descriptor.fileDescriptor).bufferedReader().readText() }

    private suspend fun waitFor(what: String, timeoutMs: Long = WAIT_MS, condition: () -> Boolean) {
        val end = System.nanoTime() + timeoutMs * 1_000_000
        while (!condition()) {
            if (System.nanoTime() > end) throw AssertionError("Timeout: $what. $report")
            kotlinx.coroutines.delay(POLL_MS)
        }
    }

    private fun await(what: String, timeoutMs: Long = WAIT_MS, condition: () -> Boolean) = runBlocking { waitFor(what, timeoutMs, condition) }

    private fun titleOf(notification: StatusBarNotification) = notification.notification.extras.getCharSequence("android.title")?.toString().orEmpty()

    /** The notification of the download job, or `null` when none shows. */
    private fun jobNotification(): StatusBarNotification? = notifications.activeNotifications.firstOrNull {
        titleOf(it).startsWith("Downloading ") || titleOf(it).startsWith("Paused")
    }

    private fun launch() {
        scenario = ActivityScenario.launch(MainActivity::class.java)
    }

    private fun pinFirstAlbum() {
        val albumId = runBlocking { core.library.albums(ListFilter(), 0, 1).rows.first().id }
        core.library.pin(PinKindView.ALBUM, albumId)
        await("the pin") { core.pins.value.isNotEmpty() }
    }

    private fun setWifiOnly(value: Boolean) = runBlocking { app.settings.update { it.copy(downloadWifiOnly = value) }.join() }

    private fun jobId() = OfflineJobService.JOB_ID

    /** The lines of `dumpsys jobscheduler` about the job of the app, as the text of one string. */
    private fun jobDump(): String {
        val dump = shell("dumpsys jobscheduler")
        val lines = dump.lines()
        val start = lines.indexOfFirst { it.contains("JOB #") && it.contains("/${jobId()}:") && it.contains(context.packageName) }
        if (start < 0) return ""
        return lines.drop(start).take(DUMP_LINES).joinToString("\n")
    }

    private fun jobState() = shell("cmd jobscheduler get-job-state ${context.packageName} ${jobId()}").trim()

    private fun logLines() = shell("logcat -d -s OfflineJob:I").lines().filter { it.contains("OfflineJob") }

    private fun readyCount() = core.downloads.value?.ready ?: 0

    private fun allReady() = core.pins.value.singleOrNull()?.let { it.songCount > 0 && it.playableCount == it.songCount } == true

    /** The `.part` files of the app. The core keeps them next to the final files. */
    private fun partFiles(): List<File> = context.filesDir.walkTopDown().filter { it.isFile && it.name.endsWith(".part") }.toList()

    // ---- tests in one process

    @Test
    fun theShellStartsTheJobAndThePauseActionOfTheNotificationWorks() {
        assumeTrue(phase == null)
        setWifiOnly(false)
        launch()
        pinFirstAlbum()
        await("the notification") { jobNotification() != null }
        val first = jobNotification()!!
        note("notification: ${titleOf(first)}, actions ${first.notification.actions.map { it.title }}, state ${jobState()}")
        assertEquals(listOf("Pause"), first.notification.actions.map { it.title.toString() })

        first.notification.actions[0].actionIntent.send()
        await("the pause") { core.downloads.value?.stopReason == StopReasonView.USER_PAUSED }
        await("the paused title") { jobNotification()?.let { titleOf(it).startsWith("Paused") } == true }
        assertEquals(listOf("Resume"), jobNotification()!!.notification.actions.map { it.title.toString() })
        val readyWhilePaused = readyCount()
        Thread.sleep(PAUSE_CHECK_MS)
        assertEquals("A file finished while paused", readyWhilePaused, readyCount())
        note("paused: ${titleOf(jobNotification()!!)}, state ${jobState()}")

        jobNotification()!!.notification.actions[0].actionIntent.send()
        await("the resume") { core.downloads.value?.stopReason == StopReasonView.NONE }
        await("the files", ALL_FILES_MS) { allReady() }
        await("the end of the notification") { jobNotification() == null }
        note("done: job state ${jobState()}")
    }

    @Test
    fun aRunByTheShellStartsTheJobWhileTheConstraintIsNotMet() {
        assumeTrue(phase == null)
        // The rule "Download only on Wi-Fi" is on and the network is metered: the job waits for its constraint.
        setWifiOnly(true)
        app.networkMeter.forceMetered(true)
        launch()
        pinFirstAlbum()
        await("the job") { jobState().isNotEmpty() && !jobState().contains("unknown", ignoreCase = true) }
        val dump = jobDump()
        note("dump before the run:\n$dump")
        assertTrue("The job has no constraint NOT_METERED: $dump", dump.contains("NOT_METERED") || dump.contains("NOT METERED") || dump.contains("not metered", ignoreCase = true))
        assertTrue(jobNotification() == null)
        assertEquals(StopReasonView.METERED, core.downloads.value?.stopReason)

        // The shell runs the job although the constraint does not hold.
        note("run -f: " + shell("cmd jobscheduler run -f ${context.packageName} ${jobId()}").trim())
        await("the notification") { jobNotification() != null }
        note("notification after run -f: ${titleOf(jobNotification()!!)}; state ${jobState()}")
        // The network rule of the core still holds the files.
        assertEquals(StopReasonView.METERED, core.downloads.value?.stopReason)
        assertEquals(0, readyCount())
    }

    @Test
    fun theConstraintOfTheJobFollowsTheRuleOnWifi() {
        assumeTrue(phase == null)
        setWifiOnly(true)
        app.networkMeter.forceMetered(true)
        launch()
        pinFirstAlbum()
        await("the job") { jobDump().isNotEmpty() }
        val held = jobDump()
        note("rule on:\n$held")
        assertTrue("No NOT_METERED in: $held", held.contains("NOT_METERED", ignoreCase = true) || held.contains("NOT METERED", ignoreCase = true))
        assertEquals(StopReasonView.METERED, core.downloads.value?.stopReason)

        setWifiOnly(false)
        await("the new job") { jobDump().let { it.isNotEmpty() && !it.contains("NOT_METERED", ignoreCase = true) && !it.contains("NOT METERED", ignoreCase = true) } }
        note("rule off:\n${jobDump()}")
        await("the downloads") { core.downloads.value?.stopReason == StopReasonView.NONE }
    }

    @Test
    fun aTimeoutOfTheSystemStopsTheJobAndTheSystemRunsItAgain() = stopAndRetry("timeout ${context.packageName} ${jobId()}", "timeout")

    @Test
    fun aStopForAConstraintStopsTheJobAndTheSystemRunsItAgain() = stopAndRetry("stop -s 6 ${context.packageName} ${jobId()}", "constraint")

    private fun stopAndRetry(command: String, label: String) {
        assumeTrue(phase == null)
        setWifiOnly(false)
        launch()
        pinFirstAlbum()
        await("the notification") { jobNotification() != null }
        await("a file in transfer") { (core.downloads.value?.active?.firstOrNull()?.bytesDone ?: 0L) > 0L }
        val readyBefore = readyCount()
        val stoppedAt = System.nanoTime()
        note("$label: ${shell("cmd jobscheduler $command").trim()}")
        await("the stop in the log") { logLines().any { it.contains("The system stopped the download job") } }
        note("$label: log ${logLines().last()}")
        await("the end of the notification") { jobNotification() == null }
        // The system retries the job at a time that it chooses (the back-off of a job is 30 seconds at least).
        await("the second run", RETRY_MS) { jobNotification() != null }
        note("$label: the job came again after ${(System.nanoTime() - stoppedAt) / 1_000_000_000} s, ready before $readyBefore")
        await("the files", ALL_FILES_MS) { allReady() }
        await("the end of the notification") { jobNotification() == null }
        // The files that were ready are not loaded again: each song has the stream calls that it needs.
        val calls = FakeServerSession.streamCalls().groupBy { it.songId }
        note("$label: stream calls ${calls.mapValues { it.value.map { call -> call.range.ifEmpty { "all" } to call.status } }}")
    }

    @Test
    fun aStopWhileTheAppIsHiddenWaitsForTheNextVisit() {
        assumeTrue(phase == null)
        setWifiOnly(false)
        launch()
        pinFirstAlbum()
        await("the notification") { jobNotification() != null }
        scenario?.close()
        scenario = null
        // The job goes on while the app is not visible.
        Thread.sleep(PAUSE_CHECK_MS)
        assertTrue("The job ended when the app left", jobNotification() != null)
        note("hidden: ${shell("cmd jobscheduler timeout ${context.packageName} ${jobId()}").trim()}")
        await("the end of the notification") { jobNotification() == null }
        // The app cannot schedule a user-initiated job now. Does the system run the retry? The test only records it.
        Thread.sleep(HIDDEN_WAIT_MS)
        val byItself = jobNotification() != null || readyCount() == 0 && jobState().contains("active", ignoreCase = true)
        note("hidden: after ${HIDDEN_WAIT_MS / 1000} s the job runs by itself: $byItself, state ${jobState()}")
        launch()
        await("the job after the visit", RETRY_MS) { jobNotification() != null || allReady() }
        await("the files", ALL_FILES_MS) { allReady() }
    }

    // ---- the denied permission

    @Test
    fun theJobRunsWithTheNotificationPermissionDenied() {
        assumeTrue(phase == "denied")
        assertFalse("The test needs the permission denied", notifications.areNotificationsEnabled())
        setWifiOnly(false)
        launch()
        pinFirstAlbum()
        await("the first file") { readyCount() >= 1 || (core.downloads.value?.active?.isNotEmpty() == true) }
        val dump = jobDump()
        note("job with the permission denied:\n$dump\nstate ${jobState()}")
        assertTrue("The job does not run: $dump", jobState().contains("active", ignoreCase = true) || dump.contains("Running", ignoreCase = true) || dump.contains("ACTIVE"))
        assertTrue("A notification shows with the permission denied", notifications.activeNotifications.none { titleOf(it).startsWith("Downloading ") })
        await("the files", ALL_FILES_MS) { allReady() }
        note("done with ${notifications.activeNotifications.size} notifications")
    }

    // ---- a stop of the process (the script `check-offline-job.sh` stops the process between the phases)

    /** Phase 1: pin and wait for a `.part` file with data. The script kills the process while the test waits. */
    @Test
    fun beforeTheKill() {
        assumeTrue(phase == "kill-1")
        setWifiOnly(false)
        launch()
        pinFirstAlbum()
        await("a part file with data") { partFiles().any { it.length() >= PART_MIN_BYTES } }
        // The script sees the file and ends the process. A test that goes on would show that the script failed.
        Thread.sleep(KILL_WAIT_MS)
        throw AssertionError("The process was not stopped")
    }

    /**
     * Phase 2: a new process. After a kill or a force-stop the system can run the job again by itself, so the files can be complete already.
     * In every case the files come to an end with a range request.
     */
    @Test
    fun afterTheKill() {
        assumeTrue(phase == "kill-2")
        val parts = partFiles()
        note("part files at the start: ${parts.map { "${it.name} ${it.length()}" }}")
        setWifiOnly(false)
        launch()
        await("the files", ALL_FILES_MS) { allReady() }
        await("no part file") { partFiles().isEmpty() }
        val ranges = FakeServerSession.streamCalls().filter { it.range.isNotEmpty() }
        note("range requests: ${ranges.map { it.range to it.status }}")
        assertTrue("No request with a range", ranges.isNotEmpty())
        assertTrue("The server did not answer a range with 206", ranges.all { it.status == 206 })
        assertTrue(ranges.any { it.range.removePrefix("bytes=").substringBefore('-').toLong() >= PART_MIN_BYTES - RANGE_BACK_BYTES })
        await("the end of the notification") { jobNotification() == null }
    }

    private companion object {
        const val FILE_BYTES = 600_000
        const val FILE_RATE = 40_000
        const val PART_MIN_BYTES = 80_000L
        /** The core asks for a range that starts a little before the end of the `.part` file. */
        const val RANGE_BACK_BYTES = 8_000L
        const val WAIT_MS = 60_000L
        const val ALL_FILES_MS = 150_000L
        const val RETRY_MS = 180_000L
        const val POLL_MS = 250L
        const val PAUSE_CHECK_MS = 2_500L
        const val KILL_WAIT_MS = 120_000L
        const val DUMP_LINES = 40
        const val HIDDEN_WAIT_MS = 40_000L
    }
}
