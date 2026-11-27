// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.grid.LazyGridItemScope
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier

/**
 * The motion of an item of a lazy list: an insert fades in, a removal fades out, and a move (a reorder) slides to the new place.
 * The places and the sizes use the spatial spec of the motion scheme, the alpha uses the effects specs.
 * The item needs a stable key.
 */
@Composable
fun LazyItemScope.itemMotion(): Modifier {
    val motion = MaterialTheme.motionScheme
    return Modifier.animateItem(
        fadeInSpec = motion.defaultEffectsSpec(),
        placementSpec = motion.defaultSpatialSpec(),
        fadeOutSpec = motion.fastEffectsSpec(),
    )
}

/** The same motion for an item of a lazy grid. */
@Composable
fun LazyGridItemScope.itemMotion(): Modifier {
    val motion = MaterialTheme.motionScheme
    return Modifier.animateItem(
        fadeInSpec = motion.defaultEffectsSpec(),
        placementSpec = motion.defaultSpatialSpec(),
        fadeOutSpec = motion.fastEffectsSpec(),
    )
}
