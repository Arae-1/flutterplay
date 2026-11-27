// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.common

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The test tag of a placeholder: a row whose page is not loaded yet. */
const val PlaceholderTag = "placeholder"

/** The faint colour of the shapes of a placeholder. */
@Composable
private fun placeholderColor() = MaterialTheme.colorScheme.surfaceContainerHighest

/** The height of the two lines of text of a row: the title and the second line. */
@Composable
private fun textLinesHeight(): Dp {
    val typography = MaterialTheme.typography
    return with(LocalDensity.current) { typography.bodyLarge.lineHeight.toDp() + typography.bodyMedium.lineHeight.toDp() }
}

/**
 * A row of a list whose page is not loaded yet. It has the layout of `ListRow` (the same padding, the cover, and two lines), so the
 * real row has the same height and the list does not jump when the page arrives. It shows shapes and no text.
 */
@Composable
fun ListRowPlaceholder(modifier: Modifier = Modifier) {
    Row(
        modifier = modifier.fillMaxWidth().testTag(PlaceholderTag).padding(start = ScreenMargin, end = ScreenMargin, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(RowCoverSize).background(placeholderColor(), RoundedCornerShape(12.dp)))
        Spacer(Modifier.width(16.dp))
        Column(verticalArrangement = Arrangement.Center) {
            Bar(width = 160.dp)
            Spacer(Modifier.height(textLinesHeight() - BarHeight * 2))
            Bar(width = 100.dp)
        }
    }
}

/** An album card whose page is not loaded yet. It has the size of `AlbumCard`: the cover, then the two lines of text. */
@Composable
fun AlbumCardPlaceholder(width: Dp, modifier: Modifier = Modifier) {
    Column(modifier = modifier.width(width).testTag(PlaceholderTag)) {
        Box(Modifier.size(width).background(placeholderColor(), RoundedCornerShape(20.dp)))
        Spacer(Modifier.height(8.dp))
        Bar(width = width * 0.7f)
        Spacer(Modifier.height(textLinesHeight() - BarHeight * 2))
        Bar(width = width * 0.45f)
    }
}

@Composable
private fun Bar(width: Dp) {
    Box(Modifier.width(width).height(BarHeight).background(placeholderColor(), RoundedCornerShape(BarHeight / 2)))
}

private val BarHeight = 10.dp
