// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.down
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * A surface with rounded corners must not cut its content at the corners. The first letter of the artist line of an album card
 * was cut because the surface clipped the content to the rounded shape, and the text sits at the left edge of the card, in the
 * last line, inside the round corner. Only the container follows the shape now.
 */
@RunWith(AndroidJUnit4::class)
class PressSurfaceClipTest {
    @get:Rule
    val compose = createComposeRule()

    private fun setUpCard() = compose.setContent {
        MaterialTheme {
            Box(Modifier.background(Color.White)) {
                PressSurface(
                    onClick = {},
                    modifier = Modifier.size(100.dp).testTag("card"),
                    shapes = PressShapes(20.dp, 14.dp),
                ) {
                    // A mark in the corner where the text of a card starts: the left edge, in the last line.
                    Box(Modifier.align(Alignment.BottomStart).size(6.dp).background(Color.Red))
                }
            }
        }
    }

    private fun cornerPixel(): Color {
        val image = compose.onNodeWithTag("card").captureToImage().toPixelMap()
        return image[1, image.height - 2]
    }

    @Test
    fun theContentReachesTheRoundCornerAtRest() {
        setUpCard()
        compose.waitForIdle()
        assertEquals(Color.Red, cornerPixel())
    }

    @Test
    fun theContentReachesTheRoundCornerWhilePressed() {
        setUpCard()
        compose.onNodeWithTag("card").performTouchInput { down(center) }
        compose.waitForIdle()
        assertEquals(Color.Red, cornerPixel())
    }
}
