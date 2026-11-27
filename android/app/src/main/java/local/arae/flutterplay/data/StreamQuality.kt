// SPDX-License-Identifier: GPL-3.0-or-later
package local.arae.flutterplay.data

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged

/** The format that the server transcodes the streams to. The core adds it to the address of each stream. */
enum class TranscodeFormat { ServerDefault, Mp3, Opus }

/** The quality of the streams on one kind of network: the maximum bit rate in kilobits per second (0 is the original file) and the format. */
data class StreamQuality(
    val maxBitRate: Int = 0,
    val format: TranscodeFormat = TranscodeFormat.ServerDefault,
)

/**
 * The quality that applies now. [metered] is true on a network that costs the user data, so the quality for "Mobile data" applies.
 * The other networks (Wi-Fi, Ethernet) use the quality for "Wi-Fi".
 */
fun AppSettings.qualityFor(metered: Boolean): StreamQuality = if (metered) mobile else wifi

/** The quality that applies now, from the settings and the state of the network. It changes with both and repeats no value. */
fun activeStreamQuality(settings: Flow<AppSettings>, metered: Flow<Boolean>): Flow<StreamQuality> =
    combine(settings, metered) { saved, isMetered -> saved.qualityFor(isMetered) }.distinctUntilChanged()
