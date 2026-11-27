// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.navigation

import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.core.animateDp
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.navigation3.runtime.NavEntry
import androidx.navigation3.runtime.NavEntryDecorator
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.scene.Scene
import androidx.navigation3.ui.LocalNavAnimatedContentScope
import androidx.navigationevent.NavigationEvent

/** The kind of a transition of the screens: a function of the scope of the animation. */
typealias NavTransition = AnimatedContentTransitionScope<Scene<NavKey>>.() -> ContentTransform

/** The metadata of the entry of a tab. A change between two tabs is a change between peers, so it has no direction. */
val TabMetadata: Map<String, Any> = mapOf("local.arae.flutterplay.tab" to true)

private val Scene<*>.isTab: Boolean get() = metadata.containsKey("local.arae.flutterplay.tab")

private fun AnimatedContentTransitionScope<Scene<NavKey>>.betweenTabs() = initialState.isTab && targetState.isTab

// Gesture: how far the screen goes with the progress of the finger. The finger is the clock, so a spring would move the
// screen too far at the start. The screen moves slowly at first and leaves the display when the gesture commits.
private val GestureTravel = Easing { it * it }
private const val GESTURE_DURATION_MS = 300
private const val GESTURE_SCALE = 0.9f
private const val PARALLAX = 6
private const val FORWARD_SHIFT = 4

/**
 * The transitions of the screens in the style of Material 3 Expressive. Positions and scales use the spatial specs of [motion],
 * the alpha uses the effects specs. A change between two tabs scales and fades (peers). A screen that opens above another slides in
 * from the side. The back gesture moves the screen with the finger (scale and slide, with no fade), as the system does.
 */
class NavTransitions(motion: MotionScheme) {
    val forward: NavTransition = {
        if (betweenTabs()) {
            ContentTransform(
                fadeIn(motion.defaultEffectsSpec()) + scaleIn(motion.defaultSpatialSpec(), initialScale = PEER_SCALE),
                fadeOut(motion.fastEffectsSpec()),
            )
        } else {
            ContentTransform(
                slideInHorizontally(motion.defaultSpatialSpec()) { it / FORWARD_SHIFT } + fadeIn(motion.defaultEffectsSpec()),
                slideOutHorizontally(motion.defaultSpatialSpec()) { -it / PARALLAX } + fadeOut(motion.defaultEffectsSpec()),
            )
        }
    }

    val back: NavTransition = {
        if (betweenTabs()) {
            ContentTransform(
                fadeIn(motion.defaultEffectsSpec()) + scaleIn(motion.defaultSpatialSpec(), initialScale = PEER_SCALE),
                fadeOut(motion.fastEffectsSpec()),
            )
        } else {
            ContentTransform(
                slideInHorizontally(motion.defaultSpatialSpec()) { -it / PARALLAX } + fadeIn(motion.defaultEffectsSpec()),
                slideOutHorizontally(motion.defaultSpatialSpec()) { it / FORWARD_SHIFT } + fadeOut(motion.defaultEffectsSpec()),
            )
        }
    }

    val predictiveBack: AnimatedContentTransitionScope<Scene<NavKey>>.(Int) -> ContentTransform = { edge ->
        // The screen follows the finger: a swipe from the left edge moves it to the right.
        val direction = if (edge == NavigationEvent.EDGE_RIGHT) -1 else 1
        ContentTransform(
            EnterTransition.None,
            slideOutHorizontally(tween(GESTURE_DURATION_MS, easing = GestureTravel)) { direction * it } +
                scaleOut(tween(GESTURE_DURATION_MS, easing = LinearEasing), targetScale = GESTURE_SCALE),
        )
    }

    private companion object {
        const val PEER_SCALE = 0.92f
    }
}

/** The corner of a screen that leaves (a pop or the back gesture). */
private val LeavingCorner = 28.dp

/**
 * The decorator of every screen. A screen has an opaque background, so two screens that overlap during a transition do not show
 * through each other. A screen that leaves gets round corners (the corners follow the transition, so they follow the finger too).
 */
val ScreenFrame: NavEntryDecorator<NavKey> = NavEntryDecorator(decorate = { entry: NavEntry<NavKey> ->
    val scope = LocalNavAnimatedContentScope.current
    val motion = MaterialTheme.motionScheme
    val corner: Dp by scope.transition.animateDp(
        transitionSpec = { motion.fastSpatialSpec() },
        label = "screenCorner",
    ) { state -> if (state == EnterExitState.PostExit) LeavingCorner else 0.dp }
    Box(
        modifier = Modifier
            .fillMaxSize()
            .clip(if (corner > 0.dp) RoundedCornerShape(corner) else RectangleShape)
            .background(MaterialTheme.colorScheme.surface),
    ) {
        entry.Content()
    }
})
