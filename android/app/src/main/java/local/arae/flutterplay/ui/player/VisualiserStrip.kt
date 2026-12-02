// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.player

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import local.arae.flutterplay.R
import local.arae.flutterplay.data.VisualiserSettings
import local.arae.flutterplay.data.VisualiserStyle

object VisualiserTags {
    const val Strip = "visualiser-strip"
    const val FullView = "visualiser-full"
    const val Preview = "visualiser-preview"
}

/**
 * Classic strip placement of the real-time audio visualiser for the player screen.
 */
@Composable
fun VisualiserStrip(
    settings: VisualiserSettings,
    modifier: Modifier = Modifier,
    surfaceColor: Color = MaterialTheme.colorScheme.surfaceContainerHigh,
) {
    if (!settings.enabled) return
    VisualiserView(
        settings = settings,
        surfaceColor = surfaceColor,
        modifier = modifier
            .fillMaxWidth()
            .height(settings.stripHeightDp.dp)
            .testTag(VisualiserTags.Strip),
    )
}

internal fun VisualiserStyle.labelRes(): Int = when (this) {
    VisualiserStyle.Bars -> R.string.visualiser_style_bars
    VisualiserStyle.MirroredBars -> R.string.visualiser_style_mirrored
    VisualiserStyle.SegmentedBars -> R.string.visualiser_style_segmented
    VisualiserStyle.SmoothWave -> R.string.visualiser_style_smooth_wave
    VisualiserStyle.MirroredWave -> R.string.visualiser_style_mirrored_wave
    VisualiserStyle.Waveform -> R.string.visualiser_style_waveform
    VisualiserStyle.Circular -> R.string.visualiser_style_circular
    VisualiserStyle.StereoVu -> R.string.visualiser_style_stereo_vu
    VisualiserStyle.Dots -> R.string.visualiser_style_dots
    VisualiserStyle.Oscilloscope -> R.string.visualiser_style_oscilloscope
}
