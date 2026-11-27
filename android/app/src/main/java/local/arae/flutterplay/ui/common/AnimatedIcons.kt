// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.annotation.DrawableRes
import local.arae.flutterplay.R

/**
 * The heart. The filled heart grows from the centre with a spatial spring when the song becomes a favourite, and the outline
 * stays under it. The icon has no description: the element around it (a toggle) names the heart for a screen reader.
 */
@Composable
fun AnimatedHeart(favourite: Boolean, tint: Color, modifier: Modifier = Modifier, size: Dp = 24.dp) {
    val fill by animateFloatAsState(if (favourite) 1f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "heart")
    Box(modifier = modifier.size(size), contentAlignment = Alignment.Center) {
        Icon(painterResource(R.drawable.ic_favorite_outline), contentDescription = null, tint = tint, modifier = Modifier.size(size))
        if (fill > 0f) {
            Icon(
                painterResource(R.drawable.ic_favorite),
                contentDescription = null,
                tint = tint,
                modifier = Modifier.size(size).scale(fill.coerceAtLeast(0f)),
            )
        }
    }
}

/**
 * A swap of two icons: the old icon shrinks and the new icon grows (spatial spring), and the alpha follows with an effects spring.
 * The icon has no description. The element around it describes the state.
 */
@Composable
fun SwappedIcon(@DrawableRes icon: Int, tint: Color, modifier: Modifier = Modifier) {
    val motion = MaterialTheme.motionScheme
    AnimatedContent(
        targetState = icon,
        modifier = modifier,
        transitionSpec = {
            (fadeIn(motion.fastEffectsSpec()) + scaleIn(motion.fastSpatialSpec(), initialScale = 0.5f)) togetherWith
                (fadeOut(motion.fastEffectsSpec()) + scaleOut(motion.fastSpatialSpec(), targetScale = 0.5f))
        },
        label = "swappedIcon",
    ) { id ->
        Icon(painterResource(id), contentDescription = null, tint = tint)
    }
}

/**
 * The play and pause icon. The triangle of play splits into the two bars of pause and back. Each corner moves from one
 * shape to the other with a spatial spring. The icon has no description: the key around it names the action.
 */
@Composable
fun PlayPauseIcon(playing: Boolean, tint: Color, modifier: Modifier = Modifier, size: Dp = 24.dp) {
    val morph by animateFloatAsState(if (playing) 1f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "playPause")
    Canvas(modifier = modifier.size(size)) {
        val unit = this.size.width / VIEWPORT
        for (part in 0..1) {
            val path = Path()
            for (corner in 0..3) {
                val from = Play[part][corner]
                val to = Pause[part][corner]
                val x = (from.x + (to.x - from.x) * morph) * unit
                val y = (from.y + (to.y - from.y) * morph) * unit
                if (corner == 0) path.moveTo(x, y) else path.lineTo(x, y)
            }
            path.close()
            drawIconPath(path, tint, unit)
        }
    }
}

private fun DrawScope.drawIconPath(path: Path, tint: Color, unit: Float) {
    drawPath(path, tint, style = Fill)
    // A stroke with round joins rounds the corners, as the rounded icon set does.
    drawPath(path, tint, style = Stroke(width = ROUNDING * unit, join = StrokeJoin.Round))
}

private const val VIEWPORT = 24f
private const val ROUNDING = 1.6f

// Both shapes have two parts with four corners each, so a corner of one shape has a partner in the other shape.
private val Play = arrayOf(
    arrayOf(Offset(8.4f, 5.6f), Offset(13f, 8.6f), Offset(13f, 15.4f), Offset(8.4f, 18.4f)),
    arrayOf(Offset(13f, 8.6f), Offset(18.4f, 12f), Offset(18.4f, 12f), Offset(13f, 15.4f)),
)
private val Pause = arrayOf(
    arrayOf(Offset(6.8f, 5.8f), Offset(9.4f, 5.8f), Offset(9.4f, 18.2f), Offset(6.8f, 18.2f)),
    arrayOf(Offset(14.6f, 5.8f), Offset(17.2f, 5.8f), Offset(17.2f, 18.2f), Offset(14.6f, 18.2f)),
)
