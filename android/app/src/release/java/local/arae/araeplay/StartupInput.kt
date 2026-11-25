// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.araeplay

import android.content.Intent

/** The release build has no start options. */
@Suppress("UNUSED_PARAMETER")
fun startupInput(intent: Intent): ShellInput = ShellInput()
