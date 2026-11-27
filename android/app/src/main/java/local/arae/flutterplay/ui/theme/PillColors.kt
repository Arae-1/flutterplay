// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver

/** The track of the pill (ANDROID_DESIGN.md, section 5.3). */
val ColorScheme.pillTrack: Color get() = surfaceContainerHigh

/** The fill of the pill: `primary` over the track, 30 percent in light mode and 25 percent in dark mode. */
fun ColorScheme.pillFill(dark: Boolean): Color =
    primary.copy(alpha = if (dark) 0.25f else 0.30f).compositeOver(pillTrack)
