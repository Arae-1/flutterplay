// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.ui.theme

import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.spring
import androidx.compose.material3.MotionScheme

/** The motion scheme of the whole app: Material 3 Expressive. `FlutterplayTheme` gives it to the theme. */
val AppMotionScheme: MotionScheme = MotionScheme.expressive()

/**
 * The spec of the cross-fade between two colour schemes (a new album, a new seed, a new mode). It is a spring of the effects
 * class: damping 1.0 as in `defaultEffectsSpec`, so the colours do not overshoot. The stiffness is 100. The effects specs of the
 * motion scheme (1600 and 800) end within 0.2 s, which reads as a switch and not as a fade. This spec ends in about 0.5 s.
 */
val ThemeColorSpec: AnimationSpec<Float> = spring(dampingRatio = 1f, stiffness = 100f)
