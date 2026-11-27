// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.FakeServerSession
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A seek in the full-screen player. The time that the player shows must go to the target at once and must not show the old position
 * again while the player has not reported the new position (the cause was: the screen read the position of the player again as soon
 * as the finger lifted). The test reads the screen through the accessibility service, with real touch events and no Compose test rule:
 * the rule steps the clock of the composition only while the test waits for idle, so it cannot show frames that run by themselves.
 * Needs the server of the playback tests (`--stream-seconds 30` or more).
 */
@RunWith(AndroidJUnit4::class)
class SeekTest {
    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val automation = InstrumentationRegistry.getInstrumentation().uiAutomation

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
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

    private fun nodes(): List<AccessibilityNodeInfo> {
        val result = mutableListOf<AccessibilityNodeInfo>()
        fun walk(node: AccessibilityNodeInfo?) {
            node ?: return
            result += node
            for (index in 0 until node.childCount) walk(node.getChild(index))
        }
        walk(automation.rootInActiveWindow)
        return result
    }

    private fun find(matches: (AccessibilityNodeInfo) -> Boolean): AccessibilityNodeInfo? = nodes().lastOrNull(matches)

    private fun waitFor(what: String, matches: (AccessibilityNodeInfo) -> Boolean): AccessibilityNodeInfo {
        val end = System.nanoTime() + WAIT_NS
        while (System.nanoTime() < end) {
            find(matches)?.let { return it }
            Thread.sleep(50)
        }
        throw AssertionError("Not found: $what")
    }

    private fun text(text: String): (AccessibilityNodeInfo) -> Boolean = { it.text?.toString() == text }

    private fun tap(x: Int, y: Int) {
        val down = SystemClock.uptimeMillis()
        for ((action, time) in listOf(MotionEvent.ACTION_DOWN to down, MotionEvent.ACTION_UP to down + 40)) {
            val event = MotionEvent.obtain(down, time, action, x.toFloat(), y.toFloat(), 0)
            event.source = InputDevice.SOURCE_TOUCHSCREEN
            automation.injectInputEvent(event, true)
            event.recycle()
            Thread.sleep(40)
        }
    }

    private fun tap(node: AccessibilityNodeInfo) {
        val bounds = android.graphics.Rect().also { node.getBoundsInScreen(it) }
        tap(bounds.centerX(), bounds.centerY())
    }

    /** The elapsed time that the player shows at the left of the line, in seconds, or null while the screen has none. */
    private fun shownSeconds(): Float? {
        // The screen below the player also has times (the lengths of songs). The elapsed time is the one at the left edge.
        val node = nodes().firstOrNull {
            it.text?.toString()?.matches(Regex("\\d+:\\d\\d")) == true && it.isVisibleToUser && boundsOf(it).left < LEFT_EDGE_PX
        } ?: return null
        val (minutes, seconds) = node.text.toString().split(":").map { it.toInt() }
        return (minutes * 60 + seconds).toFloat()
    }

    @Test
    fun theLineNeverShowsTheOldPositionAfterASeek() {
        tap(waitFor("Albums", text("Albums")))
        tap(waitFor("an album", text("Album 0000-0")))
        waitFor("a song", text("Song 0000-0-00"))
        tap(waitFor("Play", text("Play")))
        val end = System.nanoTime() + WAIT_NS
        while ((core.player.value?.positionMs ?: 0L) < 1_000L && System.nanoTime() < end) Thread.sleep(50)
        // The pill is the song title at the bottom of the display.
        tap(waitFor("the pill") { it.text?.toString() == "Song 0000-0-00" && it.isVisibleToUser && boundsOf(it).top > 1_500 })
        val line = waitFor("the line", { it.contentDescription?.toString() == "Position" })

        val durationS = core.player.value!!.durationMs / 1000f
        val targetS = durationS * 0.8f
        Thread.sleep(1_500)
        val before = shownSeconds()
        assertTrue("The player shows no time", before != null)
        assertTrue("The test needs a seek far from the old position", targetS - before!! > 5f)
        val bounds = boundsOf(line)
        val y = bounds.centerY().toFloat()
        val samples = mutableListOf<Float>()
        fun sample() = shownSeconds()?.let { samples += it }

        // A drag from the start of the line to 80 percent of it. The finger stays on the line for a moment, then it lifts.
        val start = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, start, bounds.left + bounds.width() * 0.05f, y)
        for (step in 1..10) {
            touch(MotionEvent.ACTION_MOVE, start + step * 20L, bounds.left + bounds.width() * (0.05f + 0.075f * step), y)
            Thread.sleep(20)
        }
        Thread.sleep(150)
        // The line shows the finger while it is down.
        sample()
        touch(MotionEvent.ACTION_UP, start + 400L, bounds.left + bounds.width() * 0.8f, y)

        // Sample the shown time for two seconds after the finger lifts. The time counts whole seconds, so allow one second of rounding.
        val stop = System.nanoTime() + 2_000_000_000L
        while (System.nanoTime() < stop) {
            sample()
            Thread.sleep(10)
        }
        val first = samples.indexOfFirst { it >= targetS - 1f }
        // The first sample can come before the frame that shows the finger.
        assertTrue("The line never showed the finger ($targetS s): $samples", first in 0..1)
        val back = samples.drop(first).filter { it < targetS - 1f }
        assertTrue("The time went back toward the old position ($before s) after the finger lifted: $samples", back.isEmpty())
    }

    private fun touch(action: Int, down: Long, x: Float, y: Float) {
        val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, x, y, 0)
        event.source = InputDevice.SOURCE_TOUCHSCREEN
        automation.injectInputEvent(event, true)
        event.recycle()
    }

    private fun boundsOf(node: AccessibilityNodeInfo) = android.graphics.Rect().also { node.getBoundsInScreen(it) }

    private companion object {
        const val LEFT_EDGE_PX = 200
        const val WAIT_NS = 60_000_000_000L
    }
}
