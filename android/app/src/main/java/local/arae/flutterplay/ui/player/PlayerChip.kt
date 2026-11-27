// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.ui.common.PressShapes
import local.arae.flutterplay.ui.common.PressSurface

private val ChipHeight = 32.dp
private val ChipRadius = 10.dp
private val ChipPressedRadius = 6.dp
private const val ChipPressedScale = 0.96f

/** A chip of the player and of the Queue screen: an icon (optional) and one line of text. A chip with no [onClick] is a label. */
@Composable
internal fun PlayerChip(
    @DrawableRes icon: Int?,
    text: String,
    onClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
    container: Color = MaterialTheme.colorScheme.surfaceContainerHighest,
    content: Color = MaterialTheme.colorScheme.onSurface,
) {
    val shape = modifier.height(ChipHeight)
    val body: @Composable () -> Unit = {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp).height(ChipHeight),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (icon != null) Icon(painterResource(icon), contentDescription = null, modifier = Modifier.size(18.dp), tint = content)
            Text(text = text, style = MaterialTheme.typography.labelMedium, color = content, maxLines = 1)
        }
    }
    if (onClick == null) {
        Surface(modifier = shape, shape = RoundedCornerShape(ChipRadius), color = container, content = body)
    } else {
        PressSurface(
            onClick = onClick,
            modifier = shape,
            shapes = PressShapes(ChipRadius, ChipPressedRadius),
            color = container,
            scale = ChipPressedScale,
            contentAlignment = Alignment.CenterStart,
        ) { body() }
    }
}
