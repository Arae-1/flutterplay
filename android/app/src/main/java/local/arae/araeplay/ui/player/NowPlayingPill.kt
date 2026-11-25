// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.player

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.annotation.DrawableRes
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.araeplay.R
import local.arae.araeplay.ui.theme.isAppInDarkTheme

/** The song that the pill shows. */
data class PillState(
    val title: String,
    val artist: String,
    val playing: Boolean,
    val favourite: Boolean,
    /** The share of the song that has played, from 0 up to 1. */
    val progress: Float,
)

val PillHeight = 56.dp
private val PillShape = RoundedCornerShape(20.dp)
private val CoverSize = 40.dp
private val CoverShape = RoundedCornerShape(12.dp)
private val KeyHitWidth = 48.dp
private val KeyOverlap = 4.dp
private val PlayKeySize = 40.dp
private val PlayKeyShape = RoundedCornerShape(14.dp)
private val FillEndRadius = 4.dp

/**
 * The mini player. The pill fills its background from the left edge to show the progress
 * (ANDROID_DESIGN.md, section 5.3).
 */
@Composable
fun NowPlayingPill(
    state: PillState,
    onOpen: () -> Unit,
    onPrevious: () -> Unit,
    onPlayPause: () -> Unit,
    onNext: () -> Unit,
    onFavourite: () -> Unit,
    modifier: Modifier = Modifier,
    showProgressFill: Boolean = true,
) {
    val colors = MaterialTheme.colorScheme
    val track = colors.surfaceContainerHigh
    val fill = colors.primary.copy(alpha = if (isAppInDarkTheme) 0.25f else 0.30f).compositeOver(track)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(PillHeight)
            .shadow(elevation = 4.dp, shape = PillShape)
            .clip(PillShape)
            .background(track)
            .drawBehind {
                if (showProgressFill && state.progress > 0f) {
                    val radius = FillEndRadius.toPx()
                    // The left end lies outside the pill. The clip of the pill shape cuts it.
                    drawRoundRect(
                        color = fill,
                        topLeft = Offset(-radius, 0f),
                        size = Size(size.width * state.progress + radius, size.height),
                        cornerRadius = CornerRadius(radius),
                    )
                }
            }
            .clickable(role = Role.Button, onClick = onOpen)
            .padding(start = 8.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier.size(CoverSize).clip(CoverShape).background(colors.tertiaryContainer),
            contentAlignment = Alignment.Center,
        ) {
            Icon(painterResource(R.drawable.ic_music_note), contentDescription = null, tint = colors.onTertiaryContainer)
        }
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.Center) {
            Text(
                text = state.title,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.Medium,
                color = colors.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = state.artist,
                style = MaterialTheme.typography.bodyMedium,
                color = colors.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        // The hit areas of two keys overlap by 4 dp, so the key centres are 44 dp apart.
        Row(horizontalArrangement = Arrangement.spacedBy(-KeyOverlap)) {
            Key(R.drawable.ic_skip_previous, stringResource(R.string.pill_previous), onPrevious)
            PlayKey(playing = state.playing, onClick = onPlayPause)
            Key(R.drawable.ic_skip_next, stringResource(R.string.pill_next), onNext)
            if (state.favourite) {
                Key(R.drawable.ic_favorite, stringResource(R.string.pill_favourite_on), onFavourite, colors.primary)
            } else {
                Key(R.drawable.ic_favorite_outline, stringResource(R.string.pill_favourite_off), onFavourite)
            }
        }
    }
}

@Composable
private fun Key(
    @DrawableRes icon: Int,
    description: String,
    onClick: () -> Unit,
    tint: Color = MaterialTheme.colorScheme.onSurface,
) {
    Box(
        modifier = Modifier
            .size(width = KeyHitWidth, height = KeyHitWidth)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), contentDescription = description, tint = tint)
    }
}

@Composable
private fun PlayKey(playing: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val description = stringResource(if (playing) R.string.pill_pause else R.string.pill_play)
    Box(
        modifier = Modifier
            .size(width = KeyHitWidth, height = KeyHitWidth)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier.size(PlayKeySize).clip(PlayKeyShape).background(colors.primary),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painter = painterResource(if (playing) R.drawable.ic_pause else R.drawable.ic_play_arrow),
                contentDescription = description,
                tint = colors.onPrimary,
            )
        }
    }
}
