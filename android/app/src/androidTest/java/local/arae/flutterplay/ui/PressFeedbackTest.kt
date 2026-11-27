// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui

import android.graphics.Bitmap
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelected
import androidx.compose.ui.test.junit4.v2.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.cancel
import androidx.compose.ui.test.down
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlin.math.abs
import local.arae.flutterplay.MainActivity
import local.arae.flutterplay.data.FakeServerSession
import local.arae.flutterplay.ui.player.PILL_TAG
import local.arae.flutterplay.ui.player.positionNow
import org.junit.After
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The press feedback of the custom keys. A pressed key shall change its own shape and nothing else. The tests hold a finger on a key
 * (`down` without `up`), take a screenshot of the display, and compare pixels with the screenshot of the resting state.
 * The tests need the fake server of the playback tests (`--stream-seconds 300`, see MOBILE_TESTING.md).
 */
@RunWith(AndroidJUnit4::class)
class PressFeedbackTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private var scenario: ActivityScenario<MainActivity>? = null
    private val core get() = FakeServerSession.core
    private val density get() = InstrumentationRegistry.getInstrumentation().targetContext.resources.displayMetrics.density

    @Before
    fun setUp() {
        assumeNotNull(FakeServerSession.serverUrl)
        InstrumentationRegistry.getInstrumentation().let {
            it.uiAutomation.grantRuntimePermission(it.targetContext.packageName, "android.permission.POST_NOTIFICATIONS")
        }
        FakeServerSession.signInAndSync()
        scenario = ActivityScenario.launch(MainActivity::class.java)
        waitFor { shown("Albums") }
        core.library.playSongs(listOf("s0-0-0", "s0-0-1", "s0-0-2"), 0u)
        waitFor { described("Pause") }
        // A paused song keeps the progress fill of the pill still, so the pixels of two screenshots are equal.
        compose.onAllNodes(hasContentDescription("Pause") and hasAnyAncestor(hasTestTag(PILL_TAG)))[0].performClick()
        waitFor { described("Play") }
        compose.waitForIdle()
    }

    @After
    fun tearDown() {
        scenario?.close()
        if (FakeServerSession.serverUrl != null) {
            core.library.queueClear()
            FakeServerSession.resetSettings()
            FakeServerSession.forget()
        }
    }

    @Test
    fun aPressedPlayKeyDrawsNothingOutsideItsShape() {
        val key = playKey()
        val corner = cornerOf(key, insetDp = 1f)
        val rest = screenshotPixel(corner)
        holdAndCheck(key) { pressed ->
            assertSame("The corner of the key area, outside the key shape", rest, pixelOf(pressed, corner))
        }
    }

    @Test
    fun aPressedPlayKeyChangesItsShape() {
        val key = playKey()
        // Points on the diagonal of the key, near its corner. The resting corner (14 dp) leaves the points out of the key.
        // The pressed corner (8 dp, scaled) takes some of them in.
        val points = SHAPE_PROBES_DP.map { cornerOf(key, insetDp = KEY_INSET_DP + it) }
        val rest = points.map { screenshotPixel(it) }
        holdAndCheck(key) { pressed ->
            val changed = points.indices.any { !similar(rest[it], pixelOf(pressed, points[it])) }
            assertTrue("The pressed key shall have a different shape", changed)
        }
    }

    @Test
    fun aPressedPlayKeyLeavesThePillAndTheBarAsTheyAre() {
        val key = playKey()
        val pill = compose.onNode(hasTestTag(PILL_TAG)).fetchSemanticsNode()
        val pillTrack = Point(pill.positionOnScreen.x + pill.size.width * 0.5f, pill.positionOnScreen.y + 4f * density)
        val barBackground = Point(pill.positionOnScreen.x + pill.size.width * 0.5f, pill.positionOnScreen.y + pill.size.height + 8f * density + 6f * density)
        val restTrack = screenshotPixel(pillTrack)
        val restBar = screenshotPixel(barBackground)
        holdAndCheck(key) { pressed ->
            assertSame("The track of the pill", restTrack, pixelOf(pressed, pillTrack))
            assertSame("The background of the bottom bar", restBar, pixelOf(pressed, barBackground))
        }
    }

    @Test
    fun aPressedActiveTabDrawsNothingOutsideItsIndicator() {
        val tab = compose.onAllNodes(hasText("Home") and isSelected())[0]
        val corner = cornerOf(tab, insetDp = 1f)
        val rest = screenshotPixel(corner)
        holdAndCheck(tab) { pressed ->
            assertSame("The corner of the tab area, outside the indicator", rest, pixelOf(pressed, corner))
        }
    }

    @Test
    fun theSongPositionDoesNotJumpWhenPlayStarts() {
        // The core marks the song as playing before the player sends the new position. The pill shall not extrapolate over the pause.
        Thread.sleep(PAUSE_MS)
        val before = core.player.value?.positionNow() ?: error("No player state")
        compose.onAllNodes(hasContentDescription("Play") and hasAnyAncestor(hasTestTag(PILL_TAG)))[0].performClick()
        val deadline = System.nanoTime() + SAMPLE_WINDOW_NS
        var highest = before
        while (System.nanoTime() < deadline) {
            highest = maxOf(highest, core.player.value?.positionNow() ?: 0L)
        }
        assertTrue("The position jumped from $before to $highest", highest - before < JUMP_LIMIT_MS)
    }

    private data class Point(val x: Float, val y: Float)

    private data class Rgb(val r: Int, val g: Int, val b: Int)

    private fun playKey() = compose.onAllNodes(hasContentDescription("Play") and hasAnyAncestor(hasTestTag(PILL_TAG)))[0]

    private fun cornerOf(node: SemanticsNodeInteraction, insetDp: Float): Point {
        val n = node.fetchSemanticsNode()
        return Point(n.positionOnScreen.x + insetDp * density, n.positionOnScreen.y + insetDp * density)
    }

    /** Hold a finger on [node], wait for the springs, check, and lift the finger without a click. */
    private fun holdAndCheck(node: SemanticsNodeInteraction, check: (Bitmap) -> Unit) {
        node.performTouchInput { down(center) }
        try {
            Thread.sleep(SETTLE_MS)
            compose.waitForIdle()
            check(screenshot())
        } finally {
            node.performTouchInput { cancel() }
        }
    }

    private fun screenshot(): Bitmap = checkNotNull(InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot())

    private fun screenshotPixel(point: Point) = pixelOf(screenshot(), point)

    private fun pixelOf(bitmap: Bitmap, point: Point): Rgb {
        val color = bitmap.getPixel(point.x.toInt(), point.y.toInt())
        return Rgb((color shr 16) and 0xFF, (color shr 8) and 0xFF, color and 0xFF)
    }

    private fun similar(a: Rgb, b: Rgb) =
        abs(a.r - b.r) <= TOLERANCE && abs(a.g - b.g) <= TOLERANCE && abs(a.b - b.b) <= TOLERANCE

    private fun assertSame(what: String, expected: Rgb, actual: Rgb) =
        assertTrue("$what: expected $expected but found $actual", similar(expected, actual))

    private fun shown(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun described(description: String) =
        compose.onAllNodes(hasContentDescription(description)).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(condition: () -> Boolean) = compose.waitUntil(WAIT_MS, condition)

    private companion object {
        const val WAIT_MS = 60_000L
        const val SETTLE_MS = 600L
        const val PAUSE_MS = 3_000L
        const val SAMPLE_WINDOW_NS = 400_000_000L
        const val JUMP_LIMIT_MS = 1_000L
        const val TOLERANCE = 3
        const val KEY_INSET_DP = 4f
        val SHAPE_PROBES_DP = listOf(3.3f, 3.5f, 3.7f, 3.9f, 4.1f)
    }
}
