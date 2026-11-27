// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.graphics.Bitmap
import android.graphics.Rect
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.FakeServerSession
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import kotlin.math.abs

/**
 * The handle of the progress line in the full-screen player. The handle sits in a gap with the same space on both sides. The played part
 * ends before the gap and never goes past the handle. The test takes a screenshot of the screen, measures the columns of the handle,
 * the played part, and the track, and saves a crop of the line for a look (folder `seek-bar` in the external files of the app).
 * Needs the server of the playback tests with `--stream-seconds 300`.
 */
@RunWith(AndroidJUnit4::class)
class SeekBarGeometryTest {
    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val density = context.resources.displayMetrics.density
    private val report = StringBuilder()

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        automation.grantRuntimePermission(context.packageName, "android.permission.POST_NOTIFICATIONS")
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
        File(folder(), "report.txt").writeText(report.toString())
    }

    private fun folder() = File(context.getExternalFilesDir(null), "seek-bar").also { it.mkdirs() }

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

    private fun waitFor(what: String, matches: (AccessibilityNodeInfo) -> Boolean): AccessibilityNodeInfo {
        val end = System.nanoTime() + WAIT_NS
        while (System.nanoTime() < end) {
            nodes().lastOrNull(matches)?.let { return it }
            Thread.sleep(50)
        }
        throw AssertionError("Not found: $what")
    }

    private fun boundsOf(node: AccessibilityNodeInfo) = Rect().also { node.getBoundsInScreen(it) }

    private fun touch(action: Int, down: Long, x: Float, y: Float) {
        val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, x, y, 0)
        event.source = InputDevice.SOURCE_TOUCHSCREEN
        automation.injectInputEvent(event, true)
        event.recycle()
    }

    private fun tap(node: AccessibilityNodeInfo) {
        val bounds = boundsOf(node)
        val down = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, down, bounds.centerX().toFloat(), bounds.centerY().toFloat())
        Thread.sleep(40)
        touch(MotionEvent.ACTION_UP, down, bounds.centerX().toFloat(), bounds.centerY().toFloat())
    }

    private fun tapText(text: String) = tap(waitFor(text) { it.text?.toString() == text })

    private fun openPlayer(): Rect {
        tapText("Albums")
        tapText("Album 0000-0")
        waitFor("a song") { it.text?.toString() == "Song 0000-0-00" }
        tapText("Play")
        val end = System.nanoTime() + WAIT_NS
        while ((core.player.value?.positionMs ?: 0L) < 1_000L && System.nanoTime() < end) Thread.sleep(50)
        tap(waitFor("the pill") { it.text?.toString() == "Song 0000-0-00" && it.isVisibleToUser && boundsOf(it).top > 1_500 })
        return boundsOf(waitFor("the line") { it.contentDescription?.toString() == "Position" })
    }

    private fun seekAndSettle(positionMs: Long) {
        core.library.seek(positionMs)
        Thread.sleep(SETTLE_MS)
    }

    private fun setPlaying(playing: Boolean) {
        val shown = core.player.value?.playing ?: !playing
        if (shown != playing) tap(waitFor("the play key") { it.contentDescription?.toString() == (if (playing) "Play" else "Pause") && it.isVisibleToUser })
        Thread.sleep(SETTLE_MS)
    }

    private class Columns(val handle: IntRange?, val activeRight: Int?, val trackLeft: Int?)

    private fun screenshot(): Bitmap {
        val shot = automation.takeScreenshot()
        return if (shot.config == Bitmap.Config.HARDWARE) shot.copy(Bitmap.Config.ARGB_8888, false) else shot
    }

    private fun distance(a: Int, b: Int) =
        abs(((a shr 16) and 255) - ((b shr 16) and 255)) + abs(((a shr 8) and 255) - ((b shr 8) and 255)) + abs((a and 255) - (b and 255))

    /** Measure the columns of the three parts in the screenshot [shot] for the line at [line]. */
    private fun measure(shot: Bitmap, line: Rect): Columns {
        val centre = line.centerY()
        val dp = { value: Int -> (value * density).toInt() }
        val backgroundRow = centre - dp(22)
        // The handle is 24 dp high. The wave and the stroke stay inside 10 dp around the centre.
        val handleRows = listOf(centre - dp(11), centre - dp(10))
        val bandRows = (centre - dp(5))..(centre + dp(5))
        fun ink(x: Int, y: Int) = distance(shot.getPixel(x, y), shot.getPixel(x, backgroundRow)) > INK
        val isHandle = BooleanArray(shot.width) { x -> x in line.left until line.right && handleRows.all { ink(x, it) } }
        val first = isHandle.indexOfFirst { it }
        val last = isHandle.indexOfLast { it }
        val handle = if (first < 0) null else first..last
        val handleColor = handle?.let { shot.getPixel((it.first + it.last) / 2, handleRows[0]) }
        var activeRight: Int? = null
        var trackLeft: Int? = null
        for (x in line.left until line.right) {
            // The edge of the handle has columns with a mix of colours. They belong to neither the played part nor the track.
            if (handle != null && x in (handle.first - EDGE)..(handle.last + EDGE)) continue
            val y = bandRows.maxByOrNull { distance(shot.getPixel(x, it), shot.getPixel(x, backgroundRow)) }!!
            if (!ink(x, y)) continue
            val primary = handleColor != null && distance(shot.getPixel(x, y), handleColor) < SAME_COLOUR
            if (primary && handle != null && x < handle.first) activeRight = x
            if (!primary && handle != null && x > handle.last && trackLeft == null) trackLeft = x
        }
        return Columns(handle, activeRight, trackLeft)
    }

    /** Take the screenshot, save the crop under [name], and check the gaps. */
    private fun check(name: String, line: Rect, expectActive: Boolean?, expectTrack: Boolean?) {
        val shot = screenshot()
        val columns = measure(shot, line)
        val crop = Bitmap.createBitmap(shot, 0, line.centerY() - (40 * density).toInt(), shot.width, (80 * density).toInt())
        File(folder(), "$name.png").outputStream().use { crop.compress(Bitmap.CompressFormat.PNG, 100, it) }
        val handle = columns.handle
        assertNotNull("$name: no handle", handle)
        handle!!
        val handleWidth = handle.last - handle.first + 1
        val left = columns.activeRight?.let { handle.first - it - 1 }
        val right = columns.trackLeft?.let { it - handle.last - 1 }
        report.appendLine("$name: handle ${handle.first}..${handle.last} ($handleWidth px), line ${line.left}..${line.right}, left gap $left px, right gap $right px")
        val expected = (GAP_DP * density - handleWidth) / 2
        if (left != null) assertTrue("$name: the played part touches the handle or is $left px away", left >= expected - TOLERANCE)
        if (right != null) assertTrue("$name: the track is $right px from the handle, expected about $expected", abs(right - expected) <= TOLERANCE)
        if (left != null && right != null) assertEquals("$name: the two gaps differ", left.toFloat(), right.toFloat(), TOLERANCE.toFloat())
        if (left != null) assertEquals("$name: the played part is $left px from the handle, expected about $expected", expected, left.toFloat(), TOLERANCE.toFloat())
        if (expectActive == false) assertNull("$name: a played part shows", columns.activeRight)
        if (expectActive == true) assertNotNull("$name: no played part", columns.activeRight)
        if (expectTrack == false) assertNull("$name: a track shows", columns.trackLeft)
        if (expectTrack == true) assertNotNull("$name: no track", columns.trackLeft)
    }

    @Test
    fun theHandleSitsInTheMiddleOfTheGap() {
        val line = openPlayer()
        val duration = core.player.value!!.durationMs
        assertTrue("The test needs a long song", duration >= 200_000L)

        // Playing: the wave moves.
        setPlaying(true)
        seekAndSettle(0L)
        check("playing-0", line, expectActive = null, expectTrack = true)
        seekAndSettle(duration / 2)
        check("playing-50", line, expectActive = true, expectTrack = true)
        core.library.seek(duration - 2_500L)
        Thread.sleep(300)
        check("playing-100", line, expectActive = true, expectTrack = null)

        // Paused: the line is flat.
        setPlaying(false)
        seekAndSettle(0L)
        check("paused-0", line, expectActive = false, expectTrack = true)
        seekAndSettle(duration / 2)
        check("paused-50", line, expectActive = true, expectTrack = true)
        seekAndSettle(duration - 100L)
        check("paused-100", line, expectActive = true, expectTrack = false)

        // Dragging: the finger stays down. The drag changes nothing in the player until the finger lifts.
        val y = line.centerY().toFloat()
        val start = SystemClock.uptimeMillis()
        fun move(share: Float) {
            touch(MotionEvent.ACTION_MOVE, start, line.left + (line.width() - 1) * share, y)
            Thread.sleep(DRAG_SETTLE_MS)
        }
        touch(MotionEvent.ACTION_DOWN, start, line.left + line.width() * 0.5f, y)
        for (step in 1..10) move(0.5f - 0.005f * step)
        check("dragging-50", line, expectActive = true, expectTrack = true)
        for (step in 1..10) move(0.5f * (1f - step / 10f))
        move(0f)
        check("dragging-0", line, expectActive = false, expectTrack = true)
        for (step in 1..10) move(step / 10f)
        move(1f)
        check("dragging-100", line, expectActive = true, expectTrack = false)
        move(0.3f)
        touch(MotionEvent.ACTION_UP, start, line.left + line.width() * 0.3f, y)
    }

    private companion object {
        const val WAIT_NS = 60_000_000_000L
        const val SETTLE_MS = 1_200L
        const val DRAG_SETTLE_MS = 30L
        const val GAP_DP = 16
        const val INK = 12
        const val SAME_COLOUR = 60
        const val TOLERANCE = 3
        const val EDGE = 2
    }
}
