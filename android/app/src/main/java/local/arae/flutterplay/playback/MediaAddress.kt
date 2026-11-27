// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.playback

import java.io.File

/**
 * The text that goes to `MediaItem.Builder.setUri` for an address from the core.
 *
 * The core gives the player an address (`http` or `https`) for a stream, and the path of the file for a song that is available offline.
 * A path starts with "/". The core never sends a relative path. A path becomes a `file` address, so that a name with a space, `#`, `?`,
 * or `%` is not read as the parts of an address.
 */
internal fun mediaAddress(url: String): String = if (url.startsWith('/')) File(url).toURI().toString() else url
