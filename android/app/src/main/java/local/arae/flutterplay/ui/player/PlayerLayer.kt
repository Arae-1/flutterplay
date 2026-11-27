// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.launch
import local.arae.flutterplay.data.CoreSession
import local.arae.flutterplay.ui.theme.pillTrack

private val PillRadius = 20.dp

/** The corner that the layer gets while the back gesture runs, at full progress. */
private val GestureCorner = 40.dp

/** How far the layer shrinks while the back gesture runs, at full progress. */
private const val GestureScaleDrop = 0.12f

/** The share of the opening at which the content starts to show, and the share at which it is fully visible. */
private const val CONTENT_FROM = 0.2f
private const val CONTENT_TO = 0.6f

/**
 * The layer of the full-screen player.
 *
 * The layer opens from the pill. It is a container that grows from the bounds of the pill to the whole display and takes the
 * shape and the colour of the player on the way. A spatial spring of the motion scheme drives one fraction for opening and closing.
 * The back gesture shrinks the layer toward the pill and gives it round corners. A commit closes the layer into the pill. A cancel
 * moves it back with a spring. When the queue is expanded, the gesture shrinks the panel of the queue and the commit collapses it.
 *
 * [pillBounds] gives the bounds of the pill in the window, or null when no pill is on the display (the layer then slides from the bottom).
 */
@Composable
fun PlayerLayer(
    open: Boolean,
    core: CoreSession,
    pillBounds: () -> Rect?,
    onClose: () -> Unit,
    onAlbum: (String) -> Unit,
    onArtist: (String) -> Unit,
    onPickPlaylist: (List<String>) -> Unit,
    onEqualizer: () -> Unit = {},
    onGroup: () -> Unit = {},
) {
    val motion = MaterialTheme.motionScheme
    val scope = rememberCoroutineScope()
    var expanded by rememberSaveable { mutableStateOf(false) }
    val opening = remember { Animatable(if (open) 1f else 0f) }
    val back = remember { Animatable(0f) }

    LaunchedEffect(open) { opening.animateTo(if (open) 1f else 0f, motion.defaultSpatialSpec()) }
    val visible = open || opening.value > 0.001f || opening.isRunning
    LaunchedEffect(visible) {
        if (!visible) {
            back.snapTo(0f)
            expanded = false
        }
    }

    PredictiveBackHandler(enabled = open) { events ->
        try {
            events.collect { back.snapTo(it.progress) }
            if (expanded) {
                expanded = false
                back.snapTo(0f)
            } else {
                onClose()
            }
        } catch (cancelled: CancellationException) {
            // The gesture ended without a commit. The coroutine of the handler ends, so another scope moves the layer back.
            scope.launch { back.animateTo(0f, motion.defaultSpatialSpec()) }
            throw cancelled
        }
    }
    if (!visible) return

    val surface = MaterialTheme.colorScheme.surface
    val track = MaterialTheme.colorScheme.pillTrack
    Box(
        modifier = Modifier
            .fillMaxSize()
            .graphicsLayer {
                val progress = if (expanded) 0f else back.value
                val scale = 1f - GestureScaleDrop * progress
                scaleX = scale
                scaleY = scale
                // The layer shrinks toward the pill.
                val target = pillBounds()?.center
                transformOrigin = if (target == null) TransformOrigin(0.5f, 1f) else TransformOrigin(target.x / size.width, target.y / size.height)
            }
            .drawWithContent {
                val share = opening.value.coerceIn(0f, 1f)
                val pill = pillBounds() ?: Rect(0f, size.height, size.width, size.height)
                val full = Rect(0f, 0f, size.width, size.height)
                val bounds = Rect(
                    lerp(pill.left, full.left, share),
                    lerp(pill.top, full.top, share),
                    lerp(pill.right, full.right, share),
                    lerp(pill.bottom, full.bottom, share),
                )
                val progress = if (expanded) 0f else back.value
                val corner = lerp(PillRadius.toPx(), 0f, share) + GestureCorner.toPx() * progress
                val shape = Path().apply { addRoundRect(RoundRect(bounds, CornerRadius(corner))) }
                clipPath(shape) {
                    drawRect(lerp(track, surface, share))
                    this@drawWithContent.drawContent()
                }
            },
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val share = opening.value.coerceIn(0f, 1f)
                    val pill = pillBounds() ?: Rect(0f, size.height, size.width, size.height)
                    // The content keeps its size and follows the corner of the container. The container reveals it.
                    translationX = lerp(pill.left, 0f, share)
                    translationY = lerp(pill.top, 0f, share)
                    alpha = ((share - CONTENT_FROM) / (CONTENT_TO - CONTENT_FROM)).coerceIn(0f, 1f)
                },
        ) {
            PlayerScreen(
                core = core,
                expanded = expanded,
                onExpandedChange = { expanded = it },
                panelBackProgress = { if (expanded) back.value else 0f },
                onClose = onClose,
                onAlbum = onAlbum,
                onArtist = onArtist,
                onPickPlaylist = onPickPlaylist,
                onEqualizer = onEqualizer,
                onGroup = onGroup,
            )
        }
    }
}
