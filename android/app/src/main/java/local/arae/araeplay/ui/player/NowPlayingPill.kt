// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay.ui.player

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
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
import androidx.compose.foundation.selection.toggleable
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import local.arae.araeplay.R
import local.arae.araeplay.ui.common.CoverImage
import local.arae.araeplay.ui.theme.isAppInDarkTheme
import local.arae.araeplay.ui.theme.pillFill
import local.arae.araeplay.ui.theme.pillTrack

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
private val PillShape = RoundedCornerShape(20.dp)
private val CoverSize = 40.dp
private val CoverShape = RoundedCornerShape(12.dp)
private val KeyHitWidth = 48.dp
private val KeyOverlap = 4.dp
private val PlayKeySize = 40.dp
private val PlayKeyShape = RoundedCornerShape(14.dp)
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
    Row(
        modifier = modifier
            .fillMaxWidth()
            .height(PillHeight)
            .testTag(PILL_TAG)
            .shadow(elevation = 4.dp, shape = PillShape)
            .clip(PillShape)
            .background(track)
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
            }
            .clickable(onClickLabel = openLabel, role = Role.Button, onClick = onOpen)
            .pointerInput(Unit) {
                // A swipe up opens the player, like a tap.
                val distance = SwipeUpDistance.toPx()
                var total = 0f
                detectVerticalDragGestures(
                    onDragStart = { total = 0f },
                    onDragEnd = { if (total < -distance) onOpen() },
                    onVerticalDrag = { _, amount -> total += amount },
                )
            }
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

@Composable
private fun Key(
    @DrawableRes icon: Int,
    description: String,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .size(width = KeyHitWidth, height = KeyHitWidth)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(icon), contentDescription = description, tint = MaterialTheme.colorScheme.onSurface)
    }
}

/** The heart. One label ("Favourite") and the state of a check box, so a screen reader says whether the song is a favourite. */
@Composable
private fun FavouriteKey(favourite: Boolean, onClick: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Box(
        modifier = Modifier
            .size(width = KeyHitWidth, height = KeyHitWidth)
            .clip(CircleShape)
            .toggleable(value = favourite, role = Role.Checkbox, onValueChange = { onClick() }),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painterResource(if (favourite) R.drawable.ic_favorite else R.drawable.ic_favorite_outline),
            contentDescription = stringResource(R.string.action_favourite),
            tint = if (favourite) colors.primary else colors.onSurface,
        )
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
