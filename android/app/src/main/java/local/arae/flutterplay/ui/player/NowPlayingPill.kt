// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import local.arae.flutterplay.ui.common.PressShapes
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import local.arae.flutterplay.ui.common.AnimatedHeart
import local.arae.flutterplay.ui.common.PlayPauseIcon
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.annotation.DrawableRes
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.ui.common.CoverImage
import local.arae.flutterplay.ui.common.LocalSettings
import local.arae.flutterplay.ui.common.PressArea
import local.arae.flutterplay.ui.common.PressFeedback
import local.arae.flutterplay.ui.common.pressedKeyColor
import local.arae.flutterplay.ui.common.pressClickable
import local.arae.flutterplay.ui.common.pressToggleable
import local.arae.flutterplay.ui.common.rememberPressSource
import local.arae.flutterplay.ui.theme.isAppInDarkTheme
import local.arae.flutterplay.ui.theme.pillFill
import local.arae.flutterplay.ui.theme.pillTrack

/** The song that the pill shows. */
data class PillSong(
    val title: String,
    val artist: String,
    val coverArtId: String,
    val favourite: Boolean,
)

/** The test tag of the pill. */
const val PILL_TAG = "pill"

val PillHeight = 56.dp
private val PillRadius = 20.dp
private val PillPressedRadius = 14.dp
private const val PillPressedScale = 0.98f
private val CoverSize = 40.dp
private val CoverShape = RoundedCornerShape(12.dp)
private val KeyHitWidth = 48.dp
private val KeyOverlap = 4.dp
private val PlayKeySize = 40.dp
private val PlayKeyRadius = 14.dp
private val PlayKeyPressedRadius = 8.dp
private val IconKeySize = 40.dp
private val IconKeyRadius = 20.dp
private val IconKeyPressedRadius = 12.dp
private val FillEndRadius = 4.dp
private val SwipeUpDistance = 24.dp

/**
 * The mini player. The pill fills its background from the left edge to show the progress
 * (ANDROID_DESIGN.md, section 5.3).
 */
@Composable
fun NowPlayingPill(
    song: PillSong,
    playing: Boolean,
    /** The share of the song that has played, from 0 up to 1. The pill reads it while it draws, so a change does not recompose the pill. */
    progress: () -> Float,
    onOpen: () -> Unit,
    onPrevious: () -> Unit,
    onPlayPause: () -> Unit,
    onNext: () -> Unit,
    onFavourite: () -> Unit,
    modifier: Modifier = Modifier,
    showProgressFill: Boolean = true,
) {
    val colors = MaterialTheme.colorScheme
    val track = colors.pillTrack
    val fill = colors.pillFill(isAppInDarkTheme)
    val openLabel = stringResource(R.string.pill_open_player)
    val source = rememberPressSource()
    val visualiserSettings = LocalSettings.current.visualiser
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(PillHeight)
            .testTag(PILL_TAG)
            .pressClickable(source, onClickLabel = openLabel, onClick = onOpen)
            .pointerInput(Unit) {
                // A swipe up opens the player, like a tap.
                val distance = SwipeUpDistance.toPx()
                var total = 0f
                detectVerticalDragGestures(
                    onDragStart = { total = 0f },
                    onDragEnd = { if (total < -distance) onOpen() },
                    onVerticalDrag = { _, amount -> total += amount },
                )
            },
    ) {
        PressFeedback(
            interactionSource = source,
            shapes = PressShapes(PillRadius, PillPressedRadius),
            modifier = Modifier.fillMaxSize(),
            color = track,
            scale = PillPressedScale,
            shadowElevation = 4.dp,
            contentAlignment = Alignment.CenterStart,
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .drawBehind {
                        val share = progress().coerceIn(0f, 1f)
                        if (showProgressFill && share > 0f) {
                            val radius = FillEndRadius.toPx()
                            // The left end lies outside the pill. The clip of the pill shape cuts it.
                            drawRoundRect(
                                color = fill,
                                topLeft = Offset(-radius, 0f),
                                size = Size(size.width * share + radius, size.height),
                                cornerRadius = CornerRadius(radius),
                            )
                        }
                    },
            ) {
                if (visualiserSettings.enabled && visualiserSettings.showInMiniPlayer) {
                    VisualiserView(
                        settings = visualiserSettings,
                        backdropMode = true,
                        surfaceColor = track,
                        modifier = Modifier.matchParentSize(),
                    )
                }
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(start = 8.dp, end = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                CoverImage(
                    coverArtId = song.coverArtId,
                    width = CoverSize,
                    modifier = Modifier.size(CoverSize),
                    shape = CoverShape,
                )
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.Center) {
                    Text(
                        text = song.title,
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.Medium,
                        color = colors.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = song.artist,
                        style = MaterialTheme.typography.bodyMedium,
                        color = colors.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                // The hit areas of two keys overlap by 4 dp, so the key centres are 44 dp apart.
                Row(horizontalArrangement = Arrangement.spacedBy(-KeyOverlap)) {
                    Key(R.drawable.ic_skip_previous, stringResource(R.string.pill_previous), onPrevious)
                    PlayKey(playing = playing, onClick = onPlayPause)
                    Key(R.drawable.ic_skip_next, stringResource(R.string.pill_next), onNext)
                    FavouriteKey(favourite = song.favourite, onClick = onFavourite)
                }
                }
            }
        }
    }
}

@Composable
private fun Key(
    @DrawableRes icon: Int,
    description: String,
    onClick: () -> Unit,
) {
    val source = rememberPressSource()
    val onSurface = MaterialTheme.colorScheme.onSurface
    PressArea(
        source = source,
        hit = Modifier.size(KeyHitWidth).pressClickable(source, onClick = onClick),
        visual = Modifier.size(IconKeySize),
        shapes = PressShapes(IconKeyRadius, IconKeyPressedRadius),
        color = onSurface.copy(alpha = 0f),
        pressedColor = pressedKeyColor(onSurface),
    ) {
        Icon(painterResource(icon), contentDescription = description, tint = onSurface)
    }
}

/** The heart. One label ("Favourite") and the state of a check box, so a screen reader says whether the song is a favourite. */
@Composable
private fun FavouriteKey(favourite: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val source = rememberPressSource()
    val label = stringResource(R.string.action_favourite)
    PressArea(
        source = source,
        hit = Modifier
            .size(KeyHitWidth)
            .pressToggleable(source, value = favourite, role = Role.Checkbox, onValueChange = { onClick() })
            .semantics { contentDescription = label },
        visual = Modifier.size(IconKeySize),
        shapes = PressShapes(IconKeyRadius, IconKeyPressedRadius),
        color = colors.onSurface.copy(alpha = 0f),
        pressedColor = pressedKeyColor(colors.onSurface),
    ) {
        AnimatedHeart(favourite = favourite, tint = if (favourite) colors.primary else colors.onSurface)
    }
}

@Composable
private fun PlayKey(playing: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val description = stringResource(if (playing) R.string.pill_pause else R.string.pill_play)
    val source = rememberPressSource()
    PressArea(
        source = source,
        hit = Modifier.size(KeyHitWidth).pressClickable(source, onClick = onClick).semantics { contentDescription = description },
        visual = Modifier.size(PlayKeySize),
        shapes = PressShapes(PlayKeyRadius, PlayKeyPressedRadius),
        color = colors.primary,
        pressedColor = colors.primary,
    ) {
        PlayPauseIcon(playing = playing, tint = colors.onPrimary)
    }
}
